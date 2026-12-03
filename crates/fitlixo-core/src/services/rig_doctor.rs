use crate::ports::CommandExecutor;
use crate::services::cuda_uma::{CudaUmaReport, probe_cuda_uma};
use crate::services::package_validator::{DxCacheStatus, check_nvidia_dxcache};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RigDoctorReport {
    pub git_ok: bool,
    pub cargo_ok: bool,
    pub msvc_ok: bool,
    pub windows_build: u32,
    pub is_windows_10: bool,
    pub avail_phys_mb: u64,
    pub avail_commit_mb: u64,
    pub cuda_uma: CudaUmaReport,
    pub recommended_texture_room_percent: u8,
    pub recommended_frame_gen: &'static str,
    pub dxcache: Option<DxCacheStatus>,
    pub running_runtime_processes: Vec<String>,
}

pub fn run_rig_doctor(exec: &dyn CommandExecutor) -> RigDoctorReport {
    let git_ok = exec.exists("git");
    let cargo_ok = exec.exists("cargo");
    let msvc_ok = exec.exists("cl")
        || std::path::Path::new(
            r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe",
        )
        .exists();
    let windows_build = detect_windows_build(exec);
    let is_windows_10 = windows_build > 0 && windows_build < 22000;
    let (avail_phys_mb, avail_commit_mb) = detect_memory_mb(exec);
    let cuda_uma = probe_cuda_uma(exec, avail_phys_mb, avail_commit_mb);

    let recommended_texture_room_percent = if cuda_uma.vram_mb >= 15_000 { 84 } else { 80 };
    let recommended_frame_gen =
        if cuda_uma.gpu_name.contains("RTX 40") || cuda_uma.gpu_name.contains("RTX 50") {
            "DLSS Frame Generation"
        } else if cuda_uma.gpu_name.contains("RTX 20") || cuda_uma.gpu_name.contains("RTX 30") {
            "AMD FSR 3 Frame Generation"
        } else {
            "Off"
        };

    RigDoctorReport {
        git_ok,
        cargo_ok,
        msvc_ok,
        windows_build,
        is_windows_10,
        avail_phys_mb,
        avail_commit_mb,
        cuda_uma,
        recommended_texture_room_percent,
        recommended_frame_gen,
        dxcache: check_nvidia_dxcache(),
        running_runtime_processes: detect_running_runtimes(exec),
    }
}

pub fn detect_running_runtimes(exec: &dyn CommandExecutor) -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        let mut found = Vec::new();
        if let Ok(out) = exec.run("tasklist", &["/FO", "CSV", "/NH"], None) {
            let text = out.stdout.to_ascii_lowercase();
            for target in ["darner.exe", "runtime.exe"] {
                if text.contains(target) {
                    found.push(target.to_string());
                }
            }
        }
        found
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = exec;
        Vec::new()
    }
}

pub fn kill_running_runtimes(exec: &dyn CommandExecutor) -> Result<usize, String> {
    #[cfg(target_os = "windows")]
    {
        let mut killed = 0usize;
        for target in ["darner.exe", "runtime.exe"] {
            let out = exec.run("taskkill", &["/F", "/IM", target], None)?;
            if out.success {
                killed += 1;
            }
        }
        Ok(killed)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = exec;
        Ok(0)
    }
}

fn detect_windows_build(exec: &dyn CommandExecutor) -> u32 {
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = exec.run(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "[System.Environment]::OSVersion.Version.Build",
            ],
            None,
        ) {
            return out.stdout.trim().parse::<u32>().unwrap_or(0);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = exec;
    0
}

fn detect_memory_mb(exec: &dyn CommandExecutor) -> (u64, u64) {
    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = exec.run(
            "powershell",
            &[
                "-NoProfile",
                "-Command",
                "$os = Get-CimInstance Win32_OperatingSystem; \"$($os.FreePhysicalMemory),$($os.FreeSpaceInPagingFiles)\"",
            ],
            None,
        ) && let Some((phys_kb, page_kb)) = out.stdout.trim().split_once(',')
        {
            let phys_mb = phys_kb.trim().parse::<u64>().unwrap_or(8192 * 1024) / 1024;
            let page_mb = page_kb.trim().parse::<u64>().unwrap_or(8192 * 1024) / 1024;
            return (phys_mb, phys_mb + page_mb);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = exec;
    (16384, 32768)
}
