//! The secondary-GPU **co-processor** domain (pure, `#![forbid(unsafe_code)]`).
//!
//! The second GPU is a **co-processor**: it accelerates the hot path and is
//! NEVER in it. The contract this module encodes — and the tests enforce — is:
//!
//! 1. The hot path only ever calls [`CoprocessorRing::submit`] and
//!    [`CoprocessorRing::try_take`]. Both are **non-blocking**: they never wait
//!    on the co-processor, the PCIe link, or a CUDA event. Neither takes a lock
//!    the worker can hold across a transfer.
//! 2. When the co-processor is busy, behind, or absent, `submit` **drops**
//!    (the work is recomputable on the CPU) and `try_take` returns `None` (the
//!    hot path falls back to its own value). The frame deadline is never missed
//!    because of the second GPU.
//! 3. Nothing here dereferences a GPU pointer or reads device memory. Input
//!    bytes are copied into fixed host-owned slots; the worker owns each slot
//!    until it returns it. The caller keeps its CPU value for fallback.
//!
//! This is the xmem lesson made local: the co-processor is a *fault-driven
//! servant*, not a participant in the frame. A result that is not ready is a
//! miss, not a stall.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crossbeam_queue::ArrayQueue;

/// The kinds of work the co-processor can take off the hot path. Each is a
/// pure identifier + parameters — no pointers, no device memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoprocKind {
    /// Console-swizzle → linear (the detile). `key` = the memory digest.
    Detile,
    /// Generate mip level `n` from level `n-1` (the LOD pyramid).
    MipGen,
    /// Runtime's wrapping-u64 chunk fold (distinct from the P61 launcher norma).
    WrappingFold64,
    /// Launcher Engram fingerprint batch: packed records in, one `(h1, h2)`
    /// pair per record out. The vault scanner's file hashing, off the CPU.
    EngramBatch,
    /// The launcher P61 shader norma: a `u64` chunk array in, the
    /// `fold_shaders` scalar out (the Mersenne `2^61 - 1` field).
    P61Fold,
    /// BCPack stream → unpacked BC1..BC7 block-compressed bytes.
    BcpackDecode,
    /// Build/refit a tetra-cage BVH top level.
    BvhBuild,
}

/// One unit of co-processor work. All fields are plain integers: a worker can
/// run it on the secondary GPU without the hot path ever touching device
/// memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoprocWork {
    pub kind: CoprocKind,
    /// The content key of the subject (a texture digest, a container hash, a
    /// BVH id). The result carries the same key.
    pub key: u64,
    /// The output size in bytes, for budgeting on the co-processor's VRAM.
    pub bytes: u64,
    /// A kind-specific parameter word (a mip level, a BCn format, a page
    /// count). Interpretation is the backend's; the domain never inspects it.
    pub param: u64,
}

impl CoprocWork {
    pub const fn new(kind: CoprocKind, key: u64, bytes: u64, param: u64) -> Self {
        Self {
            kind,
            key,
            bytes,
            param,
        }
    }
}

/// What came back. The hot path matches on `key`; a result whose key is not
/// the one it wanted is simply ignored (a miss it falls back from).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoprocOutcome {
    pub kind: CoprocKind,
    pub key: u64,
    /// The co-processor's content hash of the produced bytes (the bit-identity
    /// witness: it MUST equal the CPU path's hash for the same input).
    pub produced_hash: u64,
    /// The device that produced it (0 primary, 1 secondary, ...).
    pub device_id: u32,
}

/// The result of a hot-path submission. `Dropped` is never an error: the work
/// is recomputable and the hot path proceeds without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// Handed to the worker.
    Queued,
    /// The co-processor is disabled or absent: the hot path does the work
    /// itself (or skips it).
    Unavailable,
    /// The queue was full or contended: the submission never waited, and the
    /// hot path proceeds without it.
    Dropped,
}

/// Largest input/output owned by one stationary slot.
pub const WORK_BUFFER_BYTES: usize = 16 << 20;

/// The default in-flight depth. Each slot owns fixed input storage allocated
/// once; no source copy allocates in the hot path.
pub const RING_DEPTH: usize = 8;

pub(crate) struct PayloadJob {
    pub work: CoprocWork,
    pub input: Box<[u8]>,
    pub output: Box<[u8]>,
    pub len: usize,
    pub reserved_bytes: u64,
}

/// A result owns its stationary output buffer until the consumer drops it;
/// dropping returns the same buffer to the fixed pool.
pub struct CoprocResult {
    pub outcome: CoprocOutcome,
    buffer: Option<Box<[u8]>>,
    len: usize,
    free: Arc<ArrayQueue<Box<[u8]>>>,
}

impl CoprocResult {
    pub fn bytes(&self) -> &[u8] {
        match self.buffer.as_deref() {
            Some(buffer) => &buffer[..self.len],
            None => &[],
        }
    }
}

impl Drop for CoprocResult {
    fn drop(&mut self) {
        if let Some(buffer) = self.buffer.take() {
            let _ = self.free.push(buffer);
        }
    }
}

/// A bounded lock-free MPMC transport with a preallocated byte-buffer pool.
/// The hot path copies into an owned slot and returns immediately; the worker
/// returns that same slot after backend execution.
#[derive(Clone)]
pub struct CoprocessorRing {
    free: Option<Arc<ArrayQueue<Box<[u8]>>>>,
    output_free: Option<Arc<ArrayQueue<Box<[u8]>>>>,
    to_worker: Option<Arc<ArrayQueue<PayloadJob>>>,
    from_worker: Option<Arc<ArrayQueue<CoprocResult>>>,
    capacity_bytes: u64,
    committed_bytes: Arc<AtomicU64>,
}

impl CoprocessorRing {
    pub fn new(depth: usize, capacity_bytes: u64) -> Self {
        let depth = depth.clamp(1, RING_DEPTH);
        let free = Arc::new(ArrayQueue::new(depth));
        let output_free = Arc::new(ArrayQueue::new(depth));
        for _ in 0..depth {
            let buffer = vec![0; WORK_BUFFER_BYTES].into_boxed_slice();
            assert!(free.push(buffer).is_ok());
            let output = vec![0; WORK_BUFFER_BYTES].into_boxed_slice();
            assert!(output_free.push(output).is_ok());
        }
        Self {
            free: Some(free),
            output_free: Some(output_free),
            to_worker: Some(Arc::new(ArrayQueue::new(depth))),
            from_worker: Some(Arc::new(ArrayQueue::new(depth))),
            capacity_bytes,
            committed_bytes: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn disabled() -> Self {
        Self {
            free: None,
            output_free: None,
            to_worker: None,
            from_worker: None,
            capacity_bytes: 0,
            committed_bytes: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.to_worker.is_some()
    }

    /// Offer metadata and bytes. The payload is copied into an existing slot;
    /// oversize, pool exhaustion and a full ring all return without waiting.
    pub fn submit(&self, work: CoprocWork, source: &[u8]) -> SubmitOutcome {
        let (Some(free), Some(output_free), Some(queue)) =
            (&self.free, &self.output_free, &self.to_worker)
        else {
            return SubmitOutcome::Unavailable;
        };
        if source.len() > WORK_BUFFER_BYTES {
            return SubmitOutcome::Dropped;
        }
        let reserved_bytes = work.bytes;
        let mut committed = self.committed_bytes.load(Ordering::Relaxed);
        loop {
            if committed.saturating_add(reserved_bytes) > self.capacity_bytes {
                return SubmitOutcome::Dropped;
            }
            match self.committed_bytes.compare_exchange_weak(
                committed,
                committed.saturating_add(reserved_bytes),
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => committed = actual,
            }
        }
        let Some(mut buffer) = free.pop() else {
            self.release_budget(reserved_bytes);
            return SubmitOutcome::Dropped;
        };
        let Some(output) = output_free.pop() else {
            let _ = free.push(buffer);
            self.release_budget(reserved_bytes);
            return SubmitOutcome::Dropped;
        };
        buffer[..source.len()].copy_from_slice(source);
        let job = PayloadJob {
            work,
            input: buffer,
            output,
            len: source.len(),
            reserved_bytes,
        };
        match queue.push(job) {
            Ok(()) => SubmitOutcome::Queued,
            Err(job) => {
                self.release_budget(job.reserved_bytes);
                let _ = free.push(job.input);
                let _ = output_free.push(job.output);
                SubmitOutcome::Dropped
            }
        }
    }

    pub(crate) fn try_take_work(&self) -> Option<PayloadJob> {
        self.to_worker.as_ref()?.pop()
    }

    pub(crate) fn recycle_input(&self, buffer: Box<[u8]>) {
        if let Some(free) = &self.free {
            let _ = free.push(buffer);
        }
    }

    pub(crate) fn recycle_output(&self, buffer: Box<[u8]>) {
        if let Some(free) = &self.output_free {
            let _ = free.push(buffer);
        }
    }

    pub(crate) fn release_budget(&self, bytes: u64) {
        self.committed_bytes.fetch_sub(bytes, Ordering::AcqRel);
    }

    pub fn committed_bytes(&self) -> u64 {
        self.committed_bytes.load(Ordering::Relaxed)
    }

    pub(crate) fn publish(&self, outcome: CoprocOutcome, buffer: Box<[u8]>, len: usize) {
        if let (Some(results), Some(free)) = (&self.from_worker, &self.output_free) {
            let result = CoprocResult {
                outcome,
                buffer: Some(buffer),
                len,
                free: Arc::clone(free),
            };
            let _ = results.push(result);
        } else {
            drop(buffer);
        }
    }

    pub fn try_take(&self) -> Option<CoprocResult> {
        self.from_worker.as_ref()?.pop()
    }

    pub fn ready_len_hint(&self) -> usize {
        self.from_worker.as_ref().map_or(0, |queue| queue.len())
    }
}

/// A budget ledger for the co-processor's VRAM: it admits work only while it
/// fits, so a burst cannot push the secondary GPU into a slow path that would
/// (transitively) back-pressure the hot path. Pure arithmetic; testable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoprocBudget {
    /// The device's usable bytes (the soft cap).
    pub capacity_bytes: u64,
    /// The bytes committed by admitted work.
    pub committed_bytes: u64,
}

impl CoprocBudget {
    pub const fn new(capacity_bytes: u64) -> Self {
        Self {
            capacity_bytes,
            committed_bytes: 0,
        }
    }

    /// Whether `bytes` fits without exceeding the soft cap.
    pub fn admits(&self, bytes: u64) -> bool {
        self.committed_bytes.saturating_add(bytes) <= self.capacity_bytes
    }

    /// Commit admitted work(effectively re-checking) and return whether it was
    /// admitted. A refusal is not a failure: the hot path falls back.
    pub fn commit(&mut self, bytes: u64) -> bool {
        if self.admits(bytes) {
            self.committed_bytes = self.committed_bytes.saturating_add(bytes);
            true
        } else {
            false
        }
    }

    /// Release `bytes` when a result has been consumed.
    pub fn release(&mut self, bytes: u64) {
        self.committed_bytes = self.committed_bytes.saturating_sub(bytes);
    }

    /// Fraction full in permille (for a config-driven eviction floor).
    pub fn pressure_permille(&self) -> u32 {
        if self.capacity_bytes == 0 {
            return 1000;
        }
        ((self.committed_bytes as u128 * 1000) / self.capacity_bytes as u128) as u32
    }
}

/// The co-processor plan: which device takes which kind, derived purely from
/// the detected devices. The **primary is never the pre-process device** — the
/// primary belongs to the frame. With no second device the plan is empty and
/// the co-processor is disabled (the hot path is unchanged).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CoprocPlan {
    /// device_id → the kinds it serves.
    pub assignment: BTreeMap<u32, Vec<CoprocKind>>,
}

/// A detected device, as the domain sees it (no OS types).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoprocDevice {
    pub device_id: u32,
    pub vram_mb: u64,
    /// The device that owns the frame (the one the game presents on).
    pub is_primary: bool,
}

const ALL_KINDS: [CoprocKind; 7] = [
    CoprocKind::BcpackDecode,
    CoprocKind::Detile,
    CoprocKind::MipGen,
    CoprocKind::WrappingFold64,
    CoprocKind::EngramBatch,
    CoprocKind::P61Fold,
    CoprocKind::BvhBuild,
];

impl CoprocPlan {
    /// Build the plan from the detected devices. The primary is excluded from
    /// every non-frame kind; the first non-primary device becomes the
    /// co-processor. Deterministic and total.
    pub fn build(devices: &[CoprocDevice]) -> Self {
        let mut assignment: BTreeMap<u32, Vec<CoprocKind>> = BTreeMap::new();
        let mut secondary = devices.iter().filter(|d| !d.is_primary).collect::<Vec<_>>();
        // The largest non-primary VRAM first, then by id: deterministic.
        secondary.sort_by(|a, b| {
            b.vram_mb
                .cmp(&a.vram_mb)
                .then(a.device_id.cmp(&b.device_id))
        });
        if let Some(first) = secondary.first() {
            assignment.insert(first.device_id, ALL_KINDS.to_vec());
        }
        Self { assignment }
    }

    /// Whether a co-processor exists (a non-primary device was found).
    pub fn is_enabled(&self) -> bool {
        !self.assignment.is_empty()
    }

    /// The device that serves `kind`, if any.
    pub fn device_for(&self, kind: CoprocKind) -> Option<u32> {
        self.assignment
            .iter()
            .find(|(_, kinds)| kinds.contains(&kind))
            .map(|(id, _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_ring_drops_but_never_blocks_the_hot_path() {
        let ring = CoprocessorRing::new(2, 100);
        assert_eq!(
            ring.submit(CoprocWork::new(CoprocKind::Detile, 1, 10, 0), &[1]),
            SubmitOutcome::Queued
        );
        assert_eq!(
            ring.submit(CoprocWork::new(CoprocKind::Detile, 2, 10, 0), &[2]),
            SubmitOutcome::Queued
        );
        // The third never waits: it is dropped, and the caller proceeds.
        assert_eq!(
            ring.submit(CoprocWork::new(CoprocKind::Detile, 3, 10, 0), &[3]),
            SubmitOutcome::Dropped
        );
    }

    #[test]
    fn a_disabled_ring_is_a_no_op_everywhere() {
        let ring = CoprocessorRing::disabled();
        assert!(!ring.is_enabled());
        assert_eq!(
            ring.submit(CoprocWork::new(CoprocKind::MipGen, 1, 1, 0), &[1]),
            SubmitOutcome::Unavailable
        );
        assert!(ring.try_take().is_none());
    }

    #[test]
    fn results_are_taken_in_one_non_blocking_drain() {
        let ring = CoprocessorRing::new(4, 100);
        assert_eq!(
            ring.submit(CoprocWork::new(CoprocKind::Detile, 7, 8, 0), &[]),
            SubmitOutcome::Queued
        );
        let job = ring.try_take_work().expect("work slot");
        ring.publish(
            CoprocOutcome {
                kind: CoprocKind::Detile,
                key: 7,
                produced_hash: 0xabc,
                device_id: 1,
            },
            job.output,
            8,
        );
        ring.recycle_input(job.input);
        ring.release_budget(job.reserved_bytes);
        let got = ring.try_take().expect("result");
        assert_eq!(got.outcome.key, 7);
        assert_eq!(got.bytes().len(), 8);
        // The ring is empty and does not wait.
        assert!(ring.try_take().is_none());
    }

    #[test]
    fn the_budget_admits_within_the_cap_and_refuses_past_it() {
        let mut b = CoprocBudget::new(1000);
        assert!(b.commit(400));
        assert!(b.commit(600));
        assert!(!b.commit(1)); // exactly full: the next never waited
        assert_eq!(b.pressure_permille(), 1000);
        b.release(500);
        assert!(b.commit(500));
        assert_eq!(b.pressure_permille(), 1000);
    }

    #[test]
    fn the_plan_never_puts_the_primary_in_the_co_processor_role() {
        let devices = [
            CoprocDevice {
                device_id: 0,
                vram_mb: 6144,
                is_primary: true,
            },
            CoprocDevice {
                device_id: 1,
                vram_mb: 4096,
                is_primary: false,
            },
        ];
        let plan = CoprocPlan::build(&devices);
        assert!(plan.is_enabled());
        for kind in ALL_KINDS {
            assert_eq!(
                plan.device_for(kind),
                Some(1),
                "kind {kind:?} must go to the secondary"
            );
        }
    }

    #[test]
    fn a_single_gpu_plan_disables_the_co_processor() {
        let devices = [CoprocDevice {
            device_id: 0,
            vram_mb: 6144,
            is_primary: true,
        }];
        let plan = CoprocPlan::build(&devices);
        assert!(!plan.is_enabled());
        assert_eq!(plan.device_for(CoprocKind::Detile), None);
    }

    #[test]
    fn the_plan_picks_the_largest_secondary_deterministically() {
        let devices = [
            CoprocDevice {
                device_id: 0,
                vram_mb: 6144,
                is_primary: true,
            },
            CoprocDevice {
                device_id: 2,
                vram_mb: 2048,
                is_primary: false,
            },
            CoprocDevice {
                device_id: 1,
                vram_mb: 4096,
                is_primary: false,
            },
        ];
        let plan = CoprocPlan::build(&devices);
        assert_eq!(plan.device_for(CoprocKind::BvhBuild), Some(1));
    }
}
