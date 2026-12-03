use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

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
            Self::Quality => "quality",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
            Self::Ultra => "ultra",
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
    pub series_x: bool,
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
    pub fn series_x_recommended() -> Self {
        Self {
            display_name: "Series X Recommended (1080p+ Dynamic)".to_string(),
            series_x: true,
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

    pub fn series_x_no_freeze() -> Self {
        let mut p = Self::series_x_recommended();
        p.display_name = "Series X No-Freeze (Async Shaders)".to_string();
        p.shader_wait_ms = Some(0);
        p
    }

    pub fn series_s_dlss() -> Self {
        Self {
            display_name: "Series S + DLSS Quality".to_string(),
            series_x: false,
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
            "series_x_recommended".to_string(),
            Self::series_x_recommended(),
        );
        map.insert("series_x_no_freeze".to_string(), Self::series_x_no_freeze());
        map.insert("series_s_dlss".to_string(), Self::series_s_dlss());
        map
    }

    pub fn warnings(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.series_x && matches!(self.scaling_mode, ScalingMode::Dlss(_)) {
            out.push("Series X + -Dlss may render unlit on some translation layers; prefer -Lowest 1080 or Series S for DLSS.");
        }
        if matches!(
            self.ray_tracing,
            RayTracingMode::Software | RayTracingMode::HardwareDxr
        ) {
            out.push("Ray Tracing increases initial shader translation time significantly.");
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

        if self.series_x {
            args.push("-SeriesX".to_string());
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
        let mut args = vec![
            "play".to_string(),
            package_exe.display().to_string(),
            "--console".to_string(),
            if self.series_x {
                "series-x"
            } else {
                "series-s"
            }
            .to_string(),
        ];
        if preload {
            args.push("--preload".to_string());
        }
        if self.fullscreen {
            args.push("--fullscreen".to_string());
        }
        let mut env = BTreeMap::new();
        if let Some(home) = darner_home {
            env.insert("DARNER_HOME".to_string(), home.display().to_string());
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
        let mut profile = LaunchProfile::series_x_recommended();
        let cmd = profile.build_powershell_command(
            &PathBuf::from(r"C:\projects\rt\scripts\play-nvidia.ps1"),
            &PathBuf::from(r"D:\Pkg's\title.exe"),
            true,
        );
        assert!(cmd.contains("-SeriesX"));
        assert!(cmd.contains("-NoPrecompile"));
        assert!(cmd.contains("D:\\Pkg''s\\title.exe"));
        assert!(profile.warnings().is_empty());

        profile.scaling_mode = ScalingMode::Dlss(DlssMode::Quality);
        assert!(!profile.warnings().is_empty());
    }
}
