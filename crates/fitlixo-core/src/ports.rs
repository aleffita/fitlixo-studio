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
/// core never sees a device pointer. `run` is called **only on the worker
/// thread** and may block there for as long as the device takes — the hot path
/// never calls it. Returns the produced content hash so the caller can check
/// bit-identity against the CPU path.
pub trait ComputeBackend: Send {
    /// The device this backend drives (0 primary, 1 secondary, …).
    fn device_id(&self) -> u32;
    /// Usable device bytes (the soft cap the budget admits against).
    fn capacity_bytes(&self) -> u64;
    /// Run one unit of work to completion. Errors are recurred as a miss.
    fn run(&self, work: CoprocWork) -> Result<CoprocOutcome, String>;
}
