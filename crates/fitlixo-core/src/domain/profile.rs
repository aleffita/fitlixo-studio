use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::domain::string_vault::{sid, sv};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DlssMode {
    Quality,
    Balanced,
    Performance,
    Ultra,
}

impl DlssMode {
    pub fn as_cli_str(self) -> &'static str {
        match self {
            Self::Quality => sv(sid::DLSS_QUALITY),
            Self::Balanced => sv(sid::DLSS_BALANCED),
            Self::Performance => sv(sid::DLSS_PERF),
            Self::Ultra => sv(sid::DLSS_ULTRA_PERF),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum ScalingMode {
    Lowest(u16),
    Fixed(u16),
    Dlss(DlssMode),
    NoDlss,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum FrameGenMode {
    Off,
    Dlss(u8),
    Fsr3,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RayTracingMode {
    Off,
    Software,
    HardwareDxr,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrecompileMode {
    All,
    Used,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LaunchProfile {
    pub display_name: String,
    pub high_profile: bool,
    pub scaling_mode: ScalingMode,
    pub frame_gen: FrameGenMode,
    pub ray_tracing: RayTracingMode,
    pub fullscreen: bool,
    pub motion_blur: bool,
    pub precompile: PrecompileMode,
    pub log: bool,
    pub dry_run: bool,
    pub shader_wait_ms: Option<u32>,
    pub extra_more: BTreeMap<String, String>,
}

impl LaunchProfile {
    pub fn recommended_tier() -> Self {
        Self {
            display_name: sv(sid::PROF_DISP_HIGH_REC).to_string(),
            high_profile: true,
            scaling_mode: ScalingMode::Lowest(1080),
            frame_gen: FrameGenMode::Off,
            ray_tracing: RayTracingMode::Off,
            fullscreen: false,
            motion_blur: false,
            precompile: PrecompileMode::All,
            log: true,
            dry_run: false,
            shader_wait_ms: None,
            extra_more: BTreeMap::new(),
        }
    }

    pub fn async_shaders_tier() -> Self {
        let mut p = Self::recommended_tier();
        p.display_name = sv(sid::PROF_DISP_HIGH_ASYNC).to_string();
        p.shader_wait_ms = Some(0);
        p
    }

    pub fn upscaled_tier() -> Self {
        Self {
            display_name: sv(sid::PROF_DISP_COMPACT_UPSCALED).to_string(),
            high_profile: false,
            scaling_mode: ScalingMode::Dlss(DlssMode::Quality),
            frame_gen: FrameGenMode::Dlss(2),
            ray_tracing: RayTracingMode::Off,
            fullscreen: false,
            motion_blur: false,
            precompile: PrecompileMode::Used,
            log: true,
            dry_run: false,
            shader_wait_ms: None,
            extra_more: BTreeMap::new(),
        }
    }

    pub fn default_presets() -> BTreeMap<String, Self> {
        let mut map = BTreeMap::new();
        map.insert(
            sv(sid::PROF_KEY_HIGH_REC).to_string(),
            Self::recommended_tier(),
        );
        map.insert(
            sv(sid::PROF_KEY_HIGH_ASYNC).to_string(),
            Self::async_shaders_tier(),
        );
        map.insert(
            sv(sid::PROF_KEY_COMPACT_UPSCALED).to_string(),
            Self::upscaled_tier(),
        );
        map
    }

    pub fn warnings(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.high_profile && matches!(self.scaling_mode, ScalingMode::Dlss(_)) {
            out.push(sv(sid::WARN_CONSOLE_DLSS));
        }
        if matches!(
            self.ray_tracing,
            RayTracingMode::Software | RayTracingMode::HardwareDxr
        ) {
            out.push("Hardware/Software Ray Tracing increases initial shader translation time.");
        }
        out
    }

    pub fn build_powershell_command(
        &self,
        play_script: &Path,
        package_exe: &Path,
        skip_precompile_if_certified: bool,
    ) -> String {
        let quote = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
        let mut args = vec![format!("-Exe {}", quote(package_exe))];

        if self.high_profile {
            args.push(sv(sid::CLI_PS_CONSOLE_HIGH).to_string());
        }
        match self.scaling_mode {
            ScalingMode::Lowest(h) => args.push(format!("-Lowest {h}")),
            ScalingMode::Fixed(h) => args.push(format!("-Resolution {h}")),
            ScalingMode::Dlss(mode) => args.push(format!("-Dlss {}", mode.as_cli_str())),
            ScalingMode::NoDlss => args.push("-NoDlss".to_string()),
        }
        match self.frame_gen {
            FrameGenMode::Off => args.push("-NoFrameGen".to_string()),
            FrameGenMode::Dlss(n) => args.push(format!("-FrameGen {}", n.clamp(2, 6))),
            FrameGenMode::Fsr3 => args.push("-FsrFrameGen".to_string()),
        }
        match self.ray_tracing {
            RayTracingMode::Off => {}
            RayTracingMode::Software => args.push("-RayTracing".to_string()),
            RayTracingMode::HardwareDxr => args.push("-HardwareRT".to_string()),
        }
        if self.fullscreen {
            args.push("-Fullscreen".to_string());
        }
        if self.motion_blur {
            args.push("-MotionBlur".to_string());
        }
        if skip_precompile_if_certified {
            args.push("-NoPrecompile".to_string());
        } else {
            match self.precompile {
                PrecompileMode::All => args.push("-PrecompileAll".to_string()),
                PrecompileMode::Used => args.push("-PrecompileUsed".to_string()),
                PrecompileMode::None => args.push("-NoPrecompile".to_string()),
            }
        }
        if self.log {
            args.push("-Log".to_string());
        }
        if self.dry_run {
            args.push("-DryRun".to_string());
        }
        if !self.extra_more.is_empty() {
            let pairs: Vec<String> = self
                .extra_more
                .iter()
                .map(|(k, v)| format!("{k}='{}'", v.replace('\'', "''")))
                .collect();
            args.push(format!("-More @{{{}}}", pairs.join("; ")));
        }

        format!("& {} {}", quote(play_script), args.join(" "))
    }

    pub fn build_darner_args(
        &self,
        package_exe: &Path,
        preload: bool,
        darner_home: Option<&Path>,
        prompts_mode: &str,
        pipeline_workers: Option<u32>,
        texture_room_percent: Option<u8>,
    ) -> (Vec<String>, BTreeMap<String, String>) {
        let mut args = vec!["play".to_string(), package_exe.display().to_string()];
        if !self.high_profile {
            args.push(format!("--{}", sv(sid::CLI_CONSOLE_COMPACT)));
        }
        let mut res_env: Option<(&'static str, &'static str)> = None;
        match self.scaling_mode {
            ScalingMode::Fixed(720) => {
                if self.high_profile {
                    args.push(format!("--{}", sv(sid::CLI_CONSOLE_COMPACT)));
                }
                res_env = Some(("DARNER_TARGET_RES", "720"));
            }
            ScalingMode::Fixed(1440) => {
                args.push("--res".to_string());
                args.push("1440".to_string());
            }
            ScalingMode::Fixed(1080) => {
                args.push("--res".to_string());
                args.push("1080to1440".to_string());
                res_env = Some(("DARNER_TARGET_RES", "1080"));
            }
            ScalingMode::Fixed(2160) => {
                args.push("--res".to_string());
                args.push("4k".to_string());
            }
            ScalingMode::Dlss(mode) => {
                args.push("--dlss".to_string());
                args.push(mode.as_cli_str().to_string());
            }
            ScalingMode::NoDlss => {
                args.push("--dlss".to_string());
                args.push(sv(sid::DLSS_OFF).to_string());
            }
            _ => {}
        }
        match self.frame_gen {
            FrameGenMode::Dlss(mult) => {
                args.push("--fg-type".to_string());
                args.push("dlss".to_string());
                args.push("--framegen".to_string());
                args.push(mult.clamp(2, 6).to_string());
            }
            FrameGenMode::Fsr3 => {
                args.push("--fg-type".to_string());
                args.push("fsr".to_string());
                args.push("--framegen".to_string());
                args.push("2".to_string());
            }
            FrameGenMode::Off => {}
        }
        if preload {
            args.push("--preload".to_string());
        }
        if self.fullscreen {
            args.push("--set".to_string());
            args.push("DARNER_FULLSCREEN=1".to_string());
        }
        let mut env = BTreeMap::new();
        if let Some(home) = darner_home {
            env.insert("DARNER_HOME".to_string(), home.display().to_string());
            env.insert(
                "DARNER_STREAMLINE_DIR".to_string(),
                home.join("nvidia-sdk")
                    .join("Streamline")
                    .join("bin")
                    .join("x64")
                    .display()
                    .to_string(),
            );
            env.insert(
                "DARNER_FIDELITYFX_DIR".to_string(),
                home.join("fidelityfx").display().to_string(),
            );
        }
        if self.fullscreen {
            env.insert("DARNER_FULLSCREEN".to_string(), "1".to_string());
        }
        if !prompts_mode.trim().is_empty() {
            env.insert(
                "DARNER_PROMPTS".to_string(),
                prompts_mode.trim().to_string(),
            );
        }
        if let Some(workers) = pipeline_workers {
            env.insert("DARNER_PIPELINE_WORKERS".to_string(), workers.to_string());
        }
        if let Some(room) = texture_room_percent {
            env.insert("DARNER_TEXTURE_ROOM_PERCENT".to_string(), room.to_string());
        }
        if let Some((k, v)) = res_env {
            env.insert(k.to_string(), v.to_string());
        }
        if let Some(wait_ms) = self.shader_wait_ms {
            env.insert("DARNER_PIPELINE_WAIT_MS".to_string(), wait_ms.to_string());
        }
        for (k, v) in &self.extra_more {
            env.insert(k.clone(), v.clone());
        }
        (args, env)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn builds_valid_commands_and_escapes_quotes() {
        let mut profile = LaunchProfile::recommended_tier();
        let cmd = profile.build_powershell_command(
            &PathBuf::from(r"C:\projects\rt\scripts\play-nvidia.ps1"),
            &PathBuf::from(r"D:\Pkg's\title.exe"),
            true,
        );
        assert!(cmd.contains(sv(sid::CLI_PS_CONSOLE_HIGH)));
        assert!(cmd.contains("-NoPrecompile"));
        assert!(cmd.contains("D:\\Pkg''s\\title.exe"));
        assert!(profile.warnings().is_empty());

        profile.scaling_mode = ScalingMode::Dlss(DlssMode::Quality);
        assert!(!profile.warnings().is_empty());

        let compact = LaunchProfile::upscaled_tier();
        let (dargs, denv) = compact.build_darner_args(
            &PathBuf::from(r"D:\Pkg\title.exe"),
            false,
            Some(Path::new(r"Z:\Cache\home")),
            "auto",
            Some(6),
            Some(82),
        );
        assert_eq!(dargs[0], "play");
        assert!(
            !dargs
                .iter()
                .any(|a| a == "--console" || a == "--fullscreen")
        );
        assert!(dargs.contains(&format!("--{}", sv(sid::CLI_CONSOLE_COMPACT))));
        assert!(denv.contains_key("DARNER_STREAMLINE_DIR"));
        assert!(denv.contains_key("DARNER_FIDELITYFX_DIR"));
    }
}
