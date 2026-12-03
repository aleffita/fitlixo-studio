use crate::domain::math_accel::LyapunovMemoryController;
use crate::ports::CommandExecutor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CudaUmaReport {
    pub cuda_driver_present: bool,
    pub gpu_name: String,
    pub compute_cap: String,
    pub vram_mb: u64,
    pub uva_interop_eligible: bool,
    pub recommended_keep_free_mb: u32,
    pub recommended_workers: u32,
}

/// Probes host NVIDIA CUDA driver (`nvcuda.dll` / `libcuda.so.1`) and `nvidia-smi`
/// to assess Unified Virtual Addressing (UVA) & External Memory Interop readiness
/// without requiring kernel/driver patches.
pub fn probe_cuda_uma(
    exec: &dyn CommandExecutor,
    avail_phys_mb: u64,
    avail_commit_mb: u64,
) -> CudaUmaReport {
    #[cfg(target_os = "windows")]
    let cuda_driver_present = std::path::Path::new(r"C:\Windows\System32\nvcuda.dll").exists();
    #[cfg(not(target_os = "windows"))]
    let cuda_driver_present = std::path::Path::new("/usr/lib/x86_64-linux-gnu/libcuda.so.1")
        .exists()
        || std::path::Path::new("/usr/lib/libcuda.so.1").exists();

    let mut gpu_name = "Unknown / Non-NVIDIA".to_string();
    let mut compute_cap = "0.0".to_string();
    let mut vram_mb = 0u64;

    if let Ok(out) = exec.run(
        "nvidia-smi",
        &[
            "--query-gpu=name,compute_cap,memory.total",
            "--format=csv,noheader,nounits",
        ],
        None,
    ) && out.success
        && let Some(line) = out.stdout.lines().next()
    {
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        if parts.len() >= 3 {
            gpu_name = parts[0].to_string();
            compute_cap = parts[1].to_string();
            vram_mb = parts[2].parse::<u64>().unwrap_or(0);
        }
    }

    let cc_major: u32 = compute_cap
        .split('.')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let uva_interop_eligible = cuda_driver_present && cc_major >= 6;

    let mut lyapunov = LyapunovMemoryController::new();
    lyapunov.update(avail_phys_mb, avail_commit_mb);
    let recommended_workers = lyapunov.recommended_pipeline_workers();
    let recommended_keep_free_mb = if avail_phys_mb <= 18_432 { 2048 } else { 8192 };

    CudaUmaReport {
        cuda_driver_present,
        gpu_name,
        compute_cap,
        vram_mb,
        uva_interop_eligible,
        recommended_keep_free_mb,
        recommended_workers,
    }
}
