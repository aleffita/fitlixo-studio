//! The co-processor **service**: the worker thread that owns the secondary
//! GPU, plus the hot-path handle.
//!
//! The separation this enforces is the whole point:
//!
//! - The **hot path** (the frame, the launcher's progress loop, the game's
//!   present) holds only a [`CoprocessorRing`]. Its calls — `submit`,
//!   `try_take` — are asynchronous and never block (see the domain module).
//! - The **worker** thread blocks as much as it likes: it owns the device,
//!   the PCIe transfers and the CUDA events. A slow worker delays *results*,
//!   never *frames*.
//!
//! The backend is a port ([`crate::ports::ComputeBackend`]); this crate stays
//! `#![forbid(unsafe_code)]` and the real CUDA backend lives in an adapter.
//! Tests drive a deterministic mock backend.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::domain::coprocessor::{
    CoprocOutcome, CoprocPlan, CoprocWork, CoprocessorRing, RING_DEPTH,
};
use crate::ports::ComputeBackend;

/// Counters the hot path may read without synchronising (all relaxed atomics).
#[derive(Debug, Default)]
pub struct CoprocStats {
    pub submitted: AtomicU64,
    pub dropped_full: AtomicU64,
    pub completed: AtomicU64,
    pub failed: AtomicU64,
}

/// The worker and the handles to it. Dropping the `Coprocessor` stops the
/// worker and joins it; the ring may outlive it (submissions then simply drop).
pub struct Coprocessor {
    ring: CoprocessorRing,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    stats: Arc<CoprocStats>,
    device_id: u32,
}

impl Coprocessor {
    /// Start a worker on `backend`. Returns `None` when the plan has no
    /// co-processor (a single-GPU host): the caller then uses
    /// [`CoprocessorRing::disabled`] and the hot path is bit-for-bit the same
    /// as before.
    pub fn start(
        backend: Box<dyn ComputeBackend>,
        plan: &CoprocPlan,
        depth: usize,
    ) -> Option<Self> {
        if !plan.is_enabled() {
            return None;
        }
        let device_id = backend.device_id();
        // Both channels are bounded: `try_send`/`try_recv` never block. A full
        // ring drops; a slow worker cannot push back on the hot path.
        let (to_worker_tx, to_worker_rx) = mpsc::sync_channel::<CoprocWork>(depth.max(1));
        let (from_worker_tx, from_worker_rx) = mpsc::sync_channel::<CoprocOutcome>(depth.max(1));
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(CoprocStats::default());

        let stop_w = Arc::clone(&stop);
        let stats_w = Arc::clone(&stats);
        let worker = std::thread::Builder::new()
            .name(format!("fitlixo-coproc-{device_id}"))
            .spawn(move || {
                worker_loop(backend, to_worker_rx, from_worker_tx, stop_w, stats_w);
            })
            .ok()?;

        Some(Self {
            ring: CoprocessorRing::new(Some(to_worker_tx), Some(from_worker_rx)),
            stop,
            worker: Some(worker),
            stats,
            device_id,
        })
    }

    /// The hot-path handle. Cheap to clone by reference; the ring is `Sync` and
    /// its calls never block.
    pub fn ring(&self) -> &CoprocessorRing {
        &self.ring
    }

    /// The device the worker runs on.
    pub fn device_id(&self) -> u32 {
        self.device_id
    }

    /// Read-only counters (all relaxed atomics; never blocks).
    pub fn stats(&self) -> &CoprocStats {
        &self.stats
    }

    /// Ask the worker to stop and join it. Safe to call more than once.
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Unblock a worker waiting on an empty channel by dropping our sender.
        // (The worker also polls with a timeout, so this is belt and braces.)
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Coprocessor {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// The worker loop. **This is not the hot path**: it may block on `recv` and on
/// the backend's own synchronisation. It drains work until stopped, running
/// each item on the backend and forwarding the outcome.
fn worker_loop(
    backend: Box<dyn ComputeBackend>,
    rx: mpsc::Receiver<CoprocWork>,
    tx: mpsc::SyncSender<CoprocOutcome>,
    stop: Arc<AtomicBool>,
    stats: Arc<CoprocStats>,
) {
    // A short poll keeps shutdown responsive without ever blocking a producer.
    const IDLE: Duration = Duration::from_millis(50);
    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }
        match rx.recv_timeout(IDLE) {
            Ok(work) => {
                match backend.run(work) {
                    Ok(outcome) => {
                        stats.completed.fetch_add(1, Ordering::Relaxed);
                        // If the hot path's result ring is full, the outcome is
                        // dropped here — again, the hot path never blocks.
                        let _ = tx.try_send(outcome);
                    }
                    Err(_) => {
                        stats.failed.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// The default ring depth, re-exported for callers that build a ring directly.
pub const DEFAULT_DEPTH: usize = RING_DEPTH;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::coprocessor::{CoprocDevice, CoprocKind};
    use std::sync::atomic::AtomicU64;

    /// A deterministic backend: `produced_hash` = `key ^ param`, one device.
    struct MockBackend {
        device: u32,
        runs: AtomicU64,
    }

    impl ComputeBackend for MockBackend {
        fn device_id(&self) -> u32 {
            self.device
        }
        fn capacity_bytes(&self) -> u64 {
            1 << 30
        }
        fn run(&self, work: CoprocWork) -> Result<CoprocOutcome, String> {
            self.runs.fetch_add(1, Ordering::Relaxed);
            Ok(CoprocOutcome {
                kind: work.kind,
                key: work.key,
                produced_hash: work.key ^ work.param,
                device_id: self.device,
            })
        }
    }

    fn two_gpu_plan() -> CoprocPlan {
        CoprocPlan::build(&[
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
        ])
    }

    #[test]
    fn the_hot_path_submits_and_later_takes_without_blocking() {
        let backend = Box::new(MockBackend {
            device: 1,
            runs: AtomicU64::new(0),
        });
        let mut co = Coprocessor::start(backend, &two_gpu_plan(), 64).expect("co-processor");
        assert_eq!(co.device_id(), 1);
        for k in 0..8u64 {
            let outcome = co
                .ring()
                .submit(CoprocWork::new(CoprocKind::Detile, k, 4096, 7));
            assert_eq!(outcome, crate::domain::coprocessor::SubmitOutcome::Queued);
        }
        // Poll for results without a single blocking call on the hot path.
        let mut got = Vec::new();
        for _ in 0..200 {
            got.extend(co.ring().try_take());
            if got.len() == 8 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got.len(), 8);
        assert!(got.iter().all(|o| o.produced_hash == o.key ^ 7));
        assert!(co.stats().completed.load(Ordering::Relaxed) >= 8);
        co.shutdown();
    }

    #[test]
    fn a_single_gpu_host_has_no_co_processor() {
        let plan = CoprocPlan::build(&[CoprocDevice {
            device_id: 0,
            vram_mb: 6144,
            is_primary: true,
        }]);
        let backend = Box::new(MockBackend {
            device: 1,
            runs: AtomicU64::new(0),
        });
        assert!(Coprocessor::start(backend, &plan, 16).is_none());
    }

    #[test]
    fn dropping_the_coprocessor_stops_the_worker() {
        let backend = Box::new(MockBackend {
            device: 1,
            runs: AtomicU64::new(0),
        });
        let co = Coprocessor::start(backend, &two_gpu_plan(), 16).expect("co-processor");
        drop(co); // must join without hanging
    }
}
