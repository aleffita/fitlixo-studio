//! The runtime configuration service: the launcher's side of the config
//! contract.
//!
//! The launcher renders ONE canonical `darner.toml` (see
//! [`crate::domain::runtime_config`]) into the Darner home, from the lockfile
//! and the launch profile, and hands the runtime nothing but its path
//! (`DARNER_CONFIG`). No `DARNER_*` knob travels as an environment variable
//! from the launcher: the file is the source of truth and the runtime's own
//! bridge (`darner_core::fitlixo::apply_to_environment`, patch 0006)
//! materializes it inside the process at boot.
//!
//! Determinism: the same lockfile/profile renders byte-identical text, so the
//! rendered file can be hashed into a receipt and diffed between runs.

use std::path::{Path, PathBuf};

use crate::domain::coprocessor::{CoprocDevice, CoprocPlan};
use crate::domain::lockfile::FitLixoLockfile;
use crate::domain::profile::{LaunchProfile, ScalingMode};
use crate::domain::runtime_config::{CoprocessorKnobs, FitLixoKnobs, RuntimeConfig, RuntimePaths};

/// The name of the artifact inside the Darner home.
pub const CONFIG_FILE: &str = "darner.toml";

/// The path the launcher writes to (and passes as `DARNER_CONFIG`).
pub fn config_path(darner_home: &Path) -> PathBuf {
    darner_home.join(CONFIG_FILE)
}

/// Render the runtime config from the lockfile, the profile, and the
/// co-processor plan (empty for a single-GPU host).
pub fn build_runtime_config(
    lock: &FitLixoLockfile,
    profile: &LaunchProfile,
    cache_dir: &Path,
    data_dir: &Path,
    plan: &CoprocPlan,
    secondary: Option<CoprocDevice>,
    prompts: Option<String>,
) -> RuntimeConfig {
    let mut cfg = RuntimeConfig::new(RuntimePaths {
        game_dir: lock.package_dir.clone(),
        cache_dir: cache_dir.to_path_buf(),
        data_dir: data_dir.to_path_buf(),
    });
    let f1 = &profile;
    cfg.fitlixo = FitLixoKnobs {
        keep_old_shaders: true,
        force_clean_shaders: false,
        fullscreen: f1.fullscreen,
        target_res: target_res_token(&profile.scaling_mode),
        prompts,
        frame_interval_us: "uncapped".to_string(),
        levels_on_demand: "auto".to_string(),
        gpu_detile: "1".to_string(),
        preload_jobs: lock.darner.pipeline_workers.unwrap_or(0),
        pipeline_workers: lock.darner.pipeline_workers,
        texture_room_percent: lock.darner.texture_room_percent,
        pipeline_wait_ms: profile.shader_wait_ms,
        coprocessor: coprocessor_knobs(plan, secondary),
    };
    cfg
}

fn target_res_token(mode: &ScalingMode) -> Option<String> {
    match mode {
        ScalingMode::Fixed(720) => Some("720".to_string()),
        ScalingMode::Fixed(1080) => Some("1080".to_string()),
        ScalingMode::Fixed(1440) => Some("1440".to_string()),
        ScalingMode::Fixed(2160) => Some("4k".to_string()),
        _ => None,
    }
}

fn coprocessor_knobs(plan: &CoprocPlan, secondary: Option<CoprocDevice>) -> CoprocessorKnobs {
    if !plan.is_enabled() {
        return CoprocessorKnobs::default();
    }
    let device = secondary
        .filter(|d| plan.assignment.contains_key(&d.device_id))
        .unwrap_or(CoprocDevice {
            device_id: plan.assignment.keys().next().copied().unwrap_or(1),
            vram_mb: 0,
            is_primary: false,
        });
    CoprocessorKnobs {
        enabled: true,
        device_id: Some(device.device_id),
        capacity_mb: device.vram_mb,
        ring_depth: crate::domain::coprocessor::RING_DEPTH,
    }
}

/// Render + write the artifact into the Darner home, atomically. Returns the
/// path written and the rendered text (so the caller can log or hash it).
pub fn write_runtime_config(
    darner_home: &Path,
    cfg: &RuntimeConfig,
) -> Result<(PathBuf, String), String> {
    let text = cfg.render()?;
    let path = config_path(darner_home);
    cfg.write_to(&path)?;
    Ok((path, text))
}

/// Detect the CUDA devices via `nvidia-smi` (through the command port, so
/// tests fake it). The device with the most memory is the primary (the frame
/// owner); the rest are co-processor candidates. Device ids follow
/// `nvidia-smi`'s index order, which is CUDA's enumeration order.
pub fn detect_devices(exec: &dyn crate::ports::CommandExecutor) -> Vec<CoprocDevice> {
    let out = exec.run(
        "nvidia-smi",
        &["--query-gpu=index,memory.total", "--format=csv,noheader,nounits"],
        None,
    );
    let Ok(out) = out else {
        return Vec::new();
    };
    if !out.success {
        return Vec::new();
    }
    let mut devices = Vec::new();
    for line in out.stdout.lines() {
        let mut parts = line.split(',');
        let Some(index) = parts.next().and_then(|p| p.trim().parse::<u32>().ok()) else {
            continue;
        };
        let Some(vram_mb) = parts.next().and_then(|p| p.trim().parse::<u64>().ok()) else {
            continue;
        };
        devices.push(CoprocDevice {
            device_id: index,
            vram_mb,
            is_primary: false,
        });
    }
    // The largest memory is the primary: the render GPU.
    if let Some(primary) = devices
        .iter()
        .enumerate()
        .max_by_key(|(_, d)| d.vram_mb)
        .map(|(i, _)| i)
    {
        devices[primary].is_primary = true;
    }
    devices
}

/// The one call the launcher makes before ANY runtime spawn: build the
/// artifact from the lockfile, the profile, and the detected devices, and
/// write it into the Darner home. The `[paths]` reproduce the runtime's own
/// `DARNER_HOME` layout (`home\cache`, `home\data` — siblings, so the
/// runtime's validation that data is never inside the cache holds), keeping
/// the shader caches and the norma where earlier runs already left them.
pub fn ensure_written(
    lock: &FitLixoLockfile,
    profile: &LaunchProfile,
    darner_home: &Path,
    prompts: Option<String>,
    exec: &dyn crate::ports::CommandExecutor,
) -> Result<PathBuf, String> {
    let devices = detect_devices(exec);
    let cache_dir = darner_home.join("cache");
    let data_dir = darner_home.join("data");
    let cfg = build_runtime_config(
        lock,
        profile,
        &cache_dir,
        &data_dir,
        &CoprocPlan::build(&devices),
        devices.iter().copied().find(|d| !d.is_primary),
        prompts,
    );
    let (path, _text) = write_runtime_config(darner_home, &cfg)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::profile::{FrameGenMode, ScalingMode};

    fn lock() -> FitLixoLockfile {
        let mut l = FitLixoLockfile::new_default();
        l.package_dir = Some(PathBuf::from("D:/games/title"));
        l.darner.pipeline_workers = Some(8);
        l
    }

    fn profile() -> LaunchProfile {
        let mut p = LaunchProfile::recommended_tier();
        p.fullscreen = true;
        p.scaling_mode = ScalingMode::Fixed(1080);
        p
    }

    fn dual_plan() -> CoprocPlan {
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
    fn the_config_carries_the_profile_and_the_paths() {
        let cfg = build_runtime_config(
            &lock(),
            &profile(),
            Path::new("Z:/cache"),
            Path::new("D:/data"),
            &dual_plan(),
            Some(CoprocDevice {
                device_id: 1,
                vram_mb: 4096,
                is_primary: false,
            }),
            Some("auto".to_string()),
        );
        assert_eq!(
            cfg.paths.game_dir.as_deref(),
            Some(Path::new("D:/games/title"))
        );
        assert!(cfg.fitlixo.fullscreen);
        assert_eq!(cfg.fitlixo.target_res.as_deref(), Some("1080"));
        assert_eq!(cfg.fitlixo.preload_jobs, 8);
    }

    #[test]
    fn the_coprocessor_block_names_the_secondary_only() {
        let cfg = build_runtime_config(
            &lock(),
            &profile(),
            Path::new("Z:/cache"),
            Path::new("D:/data"),
            &dual_plan(),
            Some(CoprocDevice {
                device_id: 1,
                vram_mb: 4096,
                is_primary: false,
            }),
            Some("auto".to_string()),
        );
        let co = &cfg.fitlixo.coprocessor;
        assert!(co.enabled);
        assert_eq!(co.device_id, Some(1));
        assert_eq!(co.capacity_mb, 4096);
    }

    #[test]
    fn a_single_gpu_host_disables_the_coprocessor_block() {
        let plan = CoprocPlan::build(&[CoprocDevice {
            device_id: 0,
            vram_mb: 6144,
            is_primary: true,
        }]);
        let cfg = build_runtime_config(
            &lock(),
            &profile(),
            Path::new("Z:/cache"),
            Path::new("D:/data"),
            &plan,
            None,
            None,
        );
        assert!(!cfg.fitlixo.coprocessor.enabled);
        assert_eq!(cfg.fitlixo.coprocessor.device_id, None);
    }

    #[test]
    fn the_render_is_deterministic_across_calls() {
        let a = build_runtime_config(
            &lock(),
            &profile(),
            Path::new("Z:/cache"),
            Path::new("D:/data"),
            &dual_plan(),
            Some(CoprocDevice {
                device_id: 1,
                vram_mb: 4096,
                is_primary: false,
            }),
            Some("auto".to_string()),
        );
        let b = build_runtime_config(
            &lock(),
            &profile(),
            Path::new("Z:/cache"),
            Path::new("D:/data"),
            &dual_plan(),
            Some(CoprocDevice {
                device_id: 1,
                vram_mb: 4096,
                is_primary: false,
            }),
            Some("auto".to_string()),
        );
        assert_eq!(a.render().unwrap(), b.render().unwrap());
    }

    #[test]
    fn the_written_file_round_trips_from_disk() {
        let dir = std::env::temp_dir().join(format!("fitlixo-rtcfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cfg = build_runtime_config(
            &lock(),
            &profile(),
            Path::new("Z:/cache"),
            Path::new("D:/data"),
            &dual_plan(),
            Some(CoprocDevice {
                device_id: 1,
                vram_mb: 4096,
                is_primary: false,
            }),
            Some("auto".to_string()),
        );
        let (path, _text) = write_runtime_config(&dir, &cfg).unwrap();
        let back = RuntimeConfig::read_from(&path).unwrap().unwrap();
        assert_eq!(back, cfg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    use crate::ports::{CommandExecutor, CommandOutput};

    /// A fake executor with canned answers per program.
    struct FakeExec {
        nvidia_smi: Option<String>,
    }

    impl CommandExecutor for FakeExec {
        fn run(&self, program: &str, _args: &[&str], _cwd: Option<&Path>) -> Result<CommandOutput, String> {
            match program {
                "nvidia-smi" => self
                    .nvidia_smi
                    .as_ref()
                    .map(|stdout| CommandOutput {
                        success: true,
                        code: 0,
                        stdout: stdout.clone(),
                        stderr: String::new(),
                    })
                    .ok_or_else(|| "nvidia-smi not found".to_string()),
                _ => Err(format!("unexpected program {program}")),
            }
        }
        fn exists(&self, program: &str) -> bool {
            program == "nvidia-smi" && self.nvidia_smi.is_some()
        }
    }

    #[test]
    fn device_detection_makes_the_largest_vram_the_primary() {
        let exec = FakeExec {
            nvidia_smi: Some("0, 4096\n1, 6144\n".to_string()),
        };
        let devices = detect_devices(&exec);
        assert_eq!(devices.len(), 2);
        assert!(devices.iter().find(|d| d.device_id == 1).unwrap().is_primary);
        assert!(!devices.iter().find(|d| d.device_id == 0).unwrap().is_primary);
    }

    #[test]
    fn a_missing_nvidia_smi_detects_no_devices() {
        let exec = FakeExec { nvidia_smi: None };
        assert!(detect_devices(&exec).is_empty());
    }

    #[test]
    fn ensure_written_produces_the_file_the_launcher_passes() {
        let dir = std::env::temp_dir().join(format!("fitlixo-ensure-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let exec = FakeExec {
            nvidia_smi: Some("0, 6144\n1, 4096\n".to_string()),
        };
        let path =
            ensure_written(&lock(), &profile(), &home, Some("auto".to_string()), &exec).unwrap();
        assert_eq!(path, home.join("darner.toml"));
        let back = RuntimeConfig::read_from(&path).unwrap().unwrap();
        // The paths reproduce the runtime's own DARNER_HOME layout (siblings):
        assert_eq!(back.paths.cache_dir, home.join("cache"));
        assert_eq!(back.paths.data_dir, home.join("data"));
        // The dual-GPU host names the secondary.
        assert_eq!(back.fitlixo.coprocessor.device_id, Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_written_on_a_single_gpu_disables_the_coprocessor() {
        let dir = std::env::temp_dir().join(format!("fitlixo-ensure1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let exec = FakeExec {
            nvidia_smi: Some("0, 6144\n".to_string()),
        };
        let path =
            ensure_written(&lock(), &profile(), &home, Some("auto".to_string()), &exec).unwrap();
        let back = RuntimeConfig::read_from(&path).unwrap().unwrap();
        assert!(!back.fitlixo.coprocessor.enabled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_frame_gen_knobs_do_not_leak_into_the_config() {
        // The frame-gen choice travels as CLI args (`--fg-type`), not as
        // runtime knobs: the config carries the runtime's own switches.
        let mut p = profile();
        p.frame_gen = FrameGenMode::Dlss(3);
        let cfg = build_runtime_config(
            &lock(),
            &p,
            Path::new("Z:/cache"),
            Path::new("D:/data"),
            &dual_plan(),
            Some(CoprocDevice {
                device_id: 1,
                vram_mb: 4096,
                is_primary: false,
            }),
            Some("auto".to_string()),
        );
        let text = cfg.render().unwrap();
        assert!(!text.contains("framegen"), "{text}");
    }
}
