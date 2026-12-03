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
        frame_interval_us: "uncapped".to_string(),
        levels_on_demand: "auto".to_string(),
        gpu_detile: "1".to_string(),
        preload_jobs: lock.darner.pipeline_workers.unwrap_or(0),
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
        );
        let (path, _text) = write_runtime_config(&dir, &cfg).unwrap();
        let back = RuntimeConfig::read_from(&path).unwrap().unwrap();
        assert_eq!(back, cfg);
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
        );
        let text = cfg.render().unwrap();
        assert!(!text.contains("framegen"), "{text}");
    }
}
