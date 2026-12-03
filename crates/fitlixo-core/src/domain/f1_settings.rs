use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::domain::string_vault::{sid, sv};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum F1Preset {
    Custom,
    Tier1MaxFps,
    Low,
    Medium,
    High,
    VeryHigh,
    Max,
}

impl F1Preset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Custom => sv(sid::PRESET_CUSTOM),
            Self::Tier1MaxFps => sv(sid::PRESET_ULTRA_PERF),
            Self::Low => sv(sid::PRESET_LOW),
            Self::Medium => sv(sid::PRESET_MEDIUM),
            Self::High => sv(sid::PRESET_HIGH),
            Self::VeryHigh => sv(sid::PRESET_VERY_HIGH),
            Self::Max => sv(sid::PRESET_MAX),
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        let norm = s.trim().to_ascii_lowercase();
        if norm == sv(sid::PRESET_ULTRA_PERF) {
            Self::Tier1MaxFps
        } else if norm == sv(sid::PRESET_LOW) {
            Self::Low
        } else if norm == sv(sid::PRESET_MEDIUM) {
            Self::Medium
        } else if norm == sv(sid::PRESET_HIGH) {
            Self::High
        } else if norm == sv(sid::PRESET_VERY_HIGH) {
            Self::VeryHigh
        } else if norm == sv(sid::PRESET_MAX) {
            Self::Max
        } else {
            Self::Custom
        }
    }
}

/// Persisted overlay settings written to `darner-settings.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct F1Settings {
    pub entries: BTreeMap<String, String>,
    pub preserved_comments: Vec<String>,
}

impl Default for F1Settings {
    fn default() -> Self {
        let mut entries = BTreeMap::new();
        // Picture
        entries.insert("DARNER_MENU_PRESET".into(), sv(sid::PRESET_CUSTOM).into());
        entries.insert(
            "DARNER_MENU_CONSOLE".into(),
            sv(sid::CLI_CONSOLE_HIGH).into(),
        );
        entries.insert("DARNER_MENU_RES".into(), "1440".into());
        entries.insert("DARNER_MENU_S_RES".into(), "720".into());
        entries.insert("DARNER_MENU_DLSS".into(), sv(sid::DLSS_QUALITY).into());
        entries.insert("DARNER_DLSS_PRESET".into(), "default".into());
        entries.insert("DARNER_HW_RT".into(), "0".into());
        entries.insert("DARNER_BVH_BUILDER".into(), "0".into());
        entries.insert("DARNER_ADAPTER".into(), "auto".into());
        entries.insert("DARNER_MENU_FPS".into(), "none".into());
        // Lighting
        entries.insert("DARNER_AMBIENT".into(), "0.8".into());
        entries.insert("DARNER_SHADOW_LIFT".into(), "0".into());
        entries.insert("DARNER_PROBE_NEUTRAL".into(), "0".into());
        entries.insert("DARNER_AMBIENT_SPECULAR".into(), "0".into());
        entries.insert("DARNER_AMBIENT_AIR".into(), "1".into());
        entries.insert("DARNER_WATER_LIGHT".into(), "0".into());
        entries.insert("DARNER_LEAVE_OUT".into(), "1".into());
        entries.insert("DARNER_PAINTED_EVERY".into(), "off".into());
        // Memory
        entries.insert("DARNER_VRAM_BUDGET_MB".into(), "auto".into());
        entries.insert("DARNER_SOFT_VIEWS".into(), "1".into());
        entries.insert("DARNER_TEXTURE_NO_WAIT".into(), "1".into());
        entries.insert("DARNER_WC_NO_BACK".into(), "1".into());
        // Frame Generation
        entries.insert("DARNER_MENU_FRAMEGEN".into(), "off".into());
        entries.insert("DARNER_MENU_FG_TYPE".into(), "auto".into());
        entries.insert("DARNER_MOVIE_GATE".into(), "0".into());
        entries.insert("DARNER_MFG_UNLOCKER".into(), "0".into());
        entries.insert("DARNER_FORCE_MFG_RTX40".into(), "0".into());
        // Display & Info
        entries.insert("DARNER_ADVISOR".into(), "0".into());
        entries.insert("DARNER_FPS_LINE".into(), "1".into());
        entries.insert("DARNER_FULLSCREEN".into(), "0".into());
        entries.insert("DARNER_HDR".into(), "0".into());
        // Stats Panel (F3)
        entries.insert("DARNER_PANEL".into(), "0".into());
        entries.insert("DARNER_PANEL_SEE".into(), "0".into());
        entries.insert("DARNER_PANEL_FPS".into(), "1".into());
        entries.insert("DARNER_PANEL_PICTURE".into(), "1".into());
        entries.insert("DARNER_PANEL_GPU".into(), "1".into());
        entries.insert("DARNER_PANEL_GAME".into(), "1".into());
        entries.insert("DARNER_PANEL_MEMORY".into(), "1".into());
        entries.insert("DARNER_PANEL_CPU".into(), "1".into());
        entries.insert("DARNER_PANEL_SPECS".into(), "1".into());
        entries.insert("DARNER_PANEL_GRAPHS".into(), "1".into());
        entries.insert("DARNER_PANEL_COST".into(), "0".into());
        // Controls
        entries.insert("DARNER_CONTROLS".into(), "auto".into());
        entries.insert("DARNER_MOUSE_CAPTURE".into(), "0".into());
        entries.insert("DARNER_MNK".into(), "0".into());
        entries.insert("DARNER_NATIVE_MOUSE".into(), "1".into());
        entries.insert("DARNER_MENU_MOUSE".into(), "1".into());
        entries.insert("DARNER_VEHICLE_AUTO_CENTER".into(), "0".into());
        entries.insert("DARNER_IME_ENGLISH".into(), "0".into());
        entries.insert("DARNER_MENU_PAD".into(), "off".into());
        entries.insert("DARNER_PROMPTS".into(), "auto".into());
        // Advanced
        entries.insert("DARNER_EARLY_DEPTH".into(), "1".into());
        entries.insert("DARNER_RELAY".into(), "2".into());
        entries.insert("DARNER_CARD_STEPS".into(), "2".into());
        entries.insert("DARNER_PLACED_FILLS".into(), "0".into());
        entries.insert("DARNER_NARROW_BARRIERS".into(), "0".into());
        entries.insert("DARNER_INDIRECT_BATCH".into(), "2".into());
        entries.insert("DARNER_CARD_BUFFERS_MIN_KB".into(), "64".into());
        entries.insert("DARNER_PORT_CONSTANTS".into(), "0".into());
        entries.insert("DARNER_THIN".into(), "1".into());
        entries.insert("DARNER_JOIN_PARTS".into(), "8".into());
        entries.insert("DARNER_ASYNC_SUBMIT".into(), "0".into());

        Self {
            entries,
            preserved_comments: Vec::new(),
        }
    }
}

impl F1Settings {
    pub fn darner_settings_path(darner_home: Option<&Path>) -> PathBuf {
        if let Some(home) = darner_home {
            return home.join("darner-settings.txt");
        }
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        local.join("darner").join("darner-settings.txt")
    }

    pub fn get(&self, key: &str) -> &str {
        self.entries.get(key).map(String::as_str).unwrap_or("")
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.entries.insert(key.into(), value.into());
    }

    pub fn is_modified(&self, key: &str) -> bool {
        let def = Self::default();
        self.get(key) != def.get(key)
    }

    pub fn apply_preset(&mut self, preset: F1Preset) {
        self.set("DARNER_MENU_PRESET", preset.as_str());
        match preset {
            F1Preset::Custom => {}
            F1Preset::Tier1MaxFps => {
                self.set("DARNER_MENU_CONSOLE", sv(sid::CLI_CONSOLE_COMPACT));
                self.set("DARNER_MENU_S_RES", "540");
                self.set("DARNER_MENU_DLSS", sv(sid::DLSS_PERF));
                self.set("DARNER_HW_RT", "0");
                self.set("DARNER_BVH_BUILDER", "0");
                self.set("DARNER_AMBIENT", "off");
                self.set("DARNER_AMBIENT_SPECULAR", "0");
                self.set("DARNER_AMBIENT_AIR", "none");
                self.set("DARNER_SHADOW_LIFT", "0");
                self.set("DARNER_PAINTED_EVERY", "off");
            }
            F1Preset::Low => {
                self.set("DARNER_MENU_CONSOLE", sv(sid::CLI_CONSOLE_COMPACT));
                self.set("DARNER_MENU_S_RES", "540");
                self.set("DARNER_MENU_DLSS", sv(sid::DLSS_PERF));
                self.set("DARNER_HW_RT", "0");
                self.set("DARNER_BVH_BUILDER", "0");
                self.set("DARNER_AMBIENT", "0.8");
                self.set("DARNER_PAINTED_EVERY", "off");
            }
            F1Preset::Medium => {
                self.set("DARNER_MENU_CONSOLE", sv(sid::CLI_CONSOLE_COMPACT));
                self.set("DARNER_MENU_S_RES", "720");
                self.set("DARNER_MENU_DLSS", sv(sid::DLSS_QUALITY));
                self.set("DARNER_HW_RT", "0");
                self.set("DARNER_BVH_BUILDER", "0");
                self.set("DARNER_AMBIENT", "0.8");
                self.set("DARNER_PAINTED_EVERY", "off");
            }
            F1Preset::High => {
                self.set("DARNER_MENU_CONSOLE", sv(sid::CLI_CONSOLE_HIGH));
                self.set("DARNER_MENU_RES", "1080to1440");
                self.set("DARNER_MENU_DLSS", sv(sid::DLSS_QUALITY));
                self.set("DARNER_HW_RT", "0");
                self.set("DARNER_BVH_BUILDER", "0");
                self.set("DARNER_AMBIENT", "0.8");
                self.set("DARNER_PAINTED_EVERY", "off");
            }
            F1Preset::VeryHigh => {
                self.set("DARNER_MENU_CONSOLE", sv(sid::CLI_CONSOLE_HIGH));
                self.set("DARNER_MENU_RES", "1440");
                self.set("DARNER_MENU_DLSS", sv(sid::DLSS_DLAA));
                self.set("DARNER_HW_RT", "0");
                self.set("DARNER_BVH_BUILDER", "1");
                self.set("DARNER_AMBIENT", "0.8");
                self.set("DARNER_PAINTED_EVERY", "off");
            }
            F1Preset::Max => {
                self.set("DARNER_MENU_CONSOLE", sv(sid::CLI_CONSOLE_HIGH));
                self.set("DARNER_MENU_RES", "4k");
                self.set("DARNER_MENU_DLSS", sv(sid::DLSS_DLAA));
                self.set("DARNER_HW_RT", "1");
                self.set("DARNER_BVH_BUILDER", "1");
                self.set("DARNER_AMBIENT", "0.8");
                self.set("DARNER_PAINTED_EVERY", "4");
            }
        }
    }

    pub fn load_from_file(path: &Path) -> Self {
        let mut settings = Self::default();
        let Ok(raw) = std::fs::read_to_string(path) else {
            return settings;
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('#') {
                settings.preserved_comments.push(trimmed.to_string());
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                settings
                    .entries
                    .insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        settings
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = String::from("# FitLixo Studio / Darner F1 Settings\n");
        for comment in &self.preserved_comments {
            if !comment.starts_with("# FitLixo Studio") {
                out.push_str(comment);
                out.push('\n');
            }
        }
        for (k, v) in &self.entries {
            out.push_str(&format!("{k}={v}\n"));
        }
        std::fs::write(path, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f1_settings_all_presets_and_roundtrip() {
        let dir = std::env::temp_dir().join(format!("fitlixo-f1-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("darner-settings.txt");

        std::fs::write(&file, "# user note\nDARNER_CUSTOM_KEY=99\n").unwrap();
        let mut s = F1Settings::load_from_file(&file);
        assert_eq!(s.get("DARNER_CUSTOM_KEY"), "99");

        for preset in [
            F1Preset::Tier1MaxFps,
            F1Preset::Low,
            F1Preset::Medium,
            F1Preset::High,
            F1Preset::VeryHigh,
            F1Preset::Max,
        ] {
            s.apply_preset(preset);
            assert_eq!(s.get("DARNER_MENU_PRESET"), preset.as_str());
        }
        s.save_to_file(&file).unwrap();

        let reloaded = F1Settings::load_from_file(&file);
        assert_eq!(reloaded.get("DARNER_CUSTOM_KEY"), "99");
        assert_eq!(reloaded.get("DARNER_MENU_RES"), "4k");

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
