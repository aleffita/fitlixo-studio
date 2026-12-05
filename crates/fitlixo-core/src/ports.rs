use std::path::Path;

use crate::domain::coprocessor::{CoprocOutcome, CoprocWork};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub success: bool,
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Port for spawning external OS commands (enables deterministic unit/contract tests).
pub trait CommandExecutor: Send + Sync {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        cwd: Option<&Path>,
    ) -> Result<CommandOutput, String>;
    fn exists(&self, program: &str) -> bool;
}

/// Port for a compute device that runs co-processor work off the hot path.
///
/// Implementations own the device (CUDA context, PCIe streams, events); the
/// core never sees a device pointer. `run` is called only on the worker thread.
/// Input and output are borrowed slices from stationary slots, not per-job
/// allocations. Returns a witness that a consumer can check against its CPU
/// path before using the result.
pub trait ComputeBackend: Send {
    /// The device this backend drives (0 primary, 1 secondary, …).
    fn device_id(&self) -> u32;
    /// Usable device bytes (the soft cap the budget admits against).
    fn capacity_bytes(&self) -> u64;
    /// Run one work item. The backend may block; the producer never does.
    fn run(
        &self,
        work: CoprocWork,
        source: &[u8],
        output: &mut [u8],
    ) -> Result<CoprocOutcome, String>;
}

/// One input record for [`NormAccelerator::fingerprint_batch`]. The fields are
/// exactly the arguments of `EngramFingerprint::compute`, so a CPU fallback and
/// an accelerated path produce the same `(h1, h2)` pair.
pub struct FingerprintRecord<'a> {
    pub domain: u8,
    pub meta: u64,
    pub payload: &'a [u8],
}

/// A device that batches Engram fingerprinting and folds the P61 shader norma,
/// off the caller's thread. Every method returns `None` when the device is
/// unavailable or refuses the work; the caller then runs its own CPU path, so a
/// result is never required for correctness. Calls may block (they run on a
/// background scanner thread), but they never touch a device pointer.
pub trait NormAccelerator: Send + Sync {
    /// The Engram `(h1, h2)` pairs for `records`, in order, or `None` to fall
    /// back to the CPU path.
    fn fingerprint_batch(&self, records: &[FingerprintRecord<'_>]) -> Option<Vec<(u64, u64)>>;
    /// The P61 `fold_shaders` scalar of `chunks`, or `None` to fall back to
    /// `retro_compile::fold_shaders`.
    fn fold_p61(&self, chunks: &[u64]) -> Option<u64>;
}
