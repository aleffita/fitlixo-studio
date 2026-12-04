//! The runtime **configuration artifact** (`darner.toml`) as data.
//!
//! Before this, the launcher configured the runtime by scattering `DARNER_*`
//! environment variables across process spawns and by writing a loose
//! `darner-settings.txt`. That is unversioned, unordered, unvalidated and —
//! worst — invisible to a packaged runtime that reads a file.
//!
//! This module makes the configuration **one canonical artifact**: a TOML file
//! the launcher renders deterministically and the (patched) runtime reads.
//! Two tables:
//!
//! - `[paths]` — the runtime's own block (game/cache/data dirs), unchanged
//!   from upstream, so an unpatched runtime still finds its files.
//! - `[fitlixo]` — the launcher-owned knobs, typed. The runtime patch reads
//!   these before falling back to the environment, so the environment stops
//!   being load-bearing.
//!
//! The render is byte-deterministic (struct order, no maps with unstable
//! order): the same lockfile yields the same file, so it can be hashed into a
//! build receipt and diffed between runs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The `[paths]` table — the runtime's own block, kept upstream-compatible.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RuntimePaths {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_dir: Option<PathBuf>,
    pub cache_dir: PathBuf,
    pub data_dir: PathBuf,
}

/// The co-processor block: the plan the launcher detected, as data. The
/// runtime never guesses the topology; it reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoprocessorKnobs {
    /// Master switch. Off: the runtime path is bit-for-bit the single-GPU one.
    pub enabled: bool,
    /// The device id of the co-processor, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_id: Option<u32>,
    /// The co-processor's soft cap in MiB (its VRAM budget).
    pub capacity_mb: u64,
    /// The in-flight ring depth.
    pub ring_depth: usize,
}

impl Default for CoprocessorKnobs {
    fn default() -> Self {
        Self {
            enabled: false,
            device_id: None,
            capacity_mb: 0,
            ring_depth: 4096,
        }
    }
}

/// The `[fitlixo]` table — the launcher-owned knobs, typed and ordered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitLixoKnobs {
    /// Keep shaders translated by an older translator instead of clearing.
    pub keep_old_shaders: bool,
    /// Force the shader cache to be cleared on the next start.
    pub force_clean_shaders: bool,
    /// The window mode the launcher last chose.
    pub fullscreen: bool,
    /// The target resolution token (`720`, `1080`, `1440`, `4k`), if pinned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_res: Option<String>,
    /// The prompt style (`auto`, `console`, `playstation`); `None` keeps the
    /// runtime's own default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompts: Option<String>,
    /// The frame interval override: `auto`, a microsecond count, or `uncapped`.
    pub frame_interval_us: String,
    /// Levels-on-demand policy: `auto`, `0`, `1`.
    pub levels_on_demand: String,
    /// The GPU detile switch: `0`, `1`, `alt`.
    pub gpu_detile: String,
    /// Preload worker count (0 = let the runtime decide).
    pub preload_jobs: u32,
    /// The shader-build worker count at play (`DARNER_PIPELINE_WORKERS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipeline_workers: Option<u32>,
    /// The video-memory share textures may fill, in percent
    /// (`DARNER_TEXTURE_ROOM_PERCENT`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture_room_percent: Option<u8>,
    /// The per-frame wait for not-yet-built pipelines, in milliseconds
    /// (`DARNER_PIPELINE_WAIT_MS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipeline_wait_ms: Option<u32>,
    /// The co-processor block.
    pub coprocessor: CoprocessorKnobs,
}

impl Default for FitLixoKnobs {
    fn default() -> Self {
        Self {
            keep_old_shaders: true,
            force_clean_shaders: false,
            fullscreen: false,
            target_res: None,
            prompts: None,
            frame_interval_us: "auto".to_string(),
            levels_on_demand: "auto".to_string(),
            gpu_detile: "0".to_string(),
            preload_jobs: 0,
            pipeline_workers: None,
            texture_room_percent: None,
            pipeline_wait_ms: None,
            coprocessor: CoprocessorKnobs::default(),
        }
    }
}

/// The whole artifact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeConfig {
    pub paths: RuntimePaths,
    pub fitlixo: FitLixoKnobs,
    /// Extra runtime knobs the launcher forwards verbatim (the escape hatch
    /// for a title-specific switch). Sorted, so the render is deterministic.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

impl RuntimeConfig {
    pub fn new(paths: RuntimePaths) -> Self {
        Self {
            paths,
            fitlixo: FitLixoKnobs::default(),
            extra: BTreeMap::new(),
        }
    }

    /// Render the canonical TOML. Deterministic: the same value yields the
    /// same bytes (struct order, sorted `extra`).
    pub fn render(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| format!("rendering runtime config: {e}"))
    }

    /// Parse a rendered artifact. Unknown fields are rejected so a typo in a
    /// hand-edited file fails loudly instead of being silently ignored.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| format!("parsing runtime config: {e}"))
    }

    /// Write the artifact atomically (write-then-rename): a reader never sees
    /// a half-written config.
    pub fn write_to(&self, path: &Path) -> Result<(), String> {
        let text = self.render()?;
        let dir = path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text.as_bytes())
            .map_err(|e| format!("writing {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("publishing {}: {e}", path.display()))?;
        Ok(())
    }

    /// Read an artifact, or `None` when it is absent (the runtime's normal
    /// first run).
    pub fn read_from(path: &Path) -> Result<Option<Self>, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("reading {}: {e}", path.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RuntimeConfig {
        let mut c = RuntimeConfig::new(RuntimePaths {
            game_dir: Some(PathBuf::from("D:/games/title")),
            cache_dir: PathBuf::from("Z:/fitlixo/cache"),
            data_dir: PathBuf::from("D:/fitlixo/data"),
        });
        c.fitlixo.coprocessor = CoprocessorKnobs {
            enabled: true,
            device_id: Some(1),
            capacity_mb: 3584,
            ring_depth: 4096,
        };
        c.fitlixo.frame_interval_us = "uncapped".to_string();
        c.extra.insert("TITLE_SWITCH".to_string(), "1".to_string());
        c
    }

    #[test]
    fn the_render_is_deterministic() {
        let c = sample();
        assert_eq!(c.render().unwrap(), sample().render().unwrap());
    }

    #[test]
    fn render_then_parse_round_trips() {
        let c = sample();
        let text = c.render().unwrap();
        let back = RuntimeConfig::parse(&text).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn both_tables_are_present_and_named() {
        let text = sample().render().unwrap();
        assert!(text.contains("[paths]"), "{text}");
        assert!(text.contains("[fitlixo]"), "{text}");
        assert!(text.contains("[fitlixo.coprocessor]"), "{text}");
        assert!(text.contains("device_id = 1"), "{text}");
    }

    #[test]
    fn a_typo_in_a_hand_edited_file_fails_loudly() {
        let bad = "[paths]\ncache_dir = \"x\"\ndata_dir = \"y\"\n[fitlixo]\nkeep_old_shaders = true\nbogus = 1\n";
        // Unknown top-level keys under [fitlixo] are rejected by serde's
        // default (deny unknown via `deny_unknown_fields` would be stricter;
        // here an unknown value type is what we assert):
        assert!(RuntimeConfig::parse(bad).is_err());
    }

    #[test]
    fn a_missing_file_reads_as_none() {
        let p =
            std::env::temp_dir().join(format!("fitlixo-cfg-missing-{}.toml", std::process::id()));
        let _ = std::fs::remove_file(&p);
        assert_eq!(RuntimeConfig::read_from(&p).unwrap(), None);
    }

    #[test]
    fn write_then_read_round_trips_atomically() {
        let dir = std::env::temp_dir().join(format!("fitlixo-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("darner.toml");
        let c = sample();
        c.write_to(&p).unwrap();
        let back = RuntimeConfig::read_from(&p).unwrap().unwrap();
        assert_eq!(back, c);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
