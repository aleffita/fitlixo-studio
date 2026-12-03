use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::domain::profile::LaunchProfile;
use crate::domain::string_vault::{sid, sv};

pub const LOCKFILE_SCHEMA_VERSION: u32 = 2;

pub fn default_darner_repo() -> &'static str {
    sv(sid::REPO_DARNER_DEFAULT)
}

pub fn default_xmem_repo() -> &'static str {
    sv(sid::REPO_XMEM_DEFAULT)
}

#[derive(Debug, Error)]
pub enum LockfileError {
    #[error("IO error accessing lockfile: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeBackend {
    #[default]
    Darner,
    XMem,
    SourceLayer,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DarnerConfig {
    pub repo_url: String,
    pub darner_dir: PathBuf,
    pub darner_exe_path: Option<PathBuf>,
    pub darner_home: Option<PathBuf>,
    pub release_tag: String,
    pub prompts_mode: String,
    pub pipeline_workers: Option<u32>,
    pub texture_room_percent: Option<u8>,
    pub use_prebuilt_release: bool,
    /// The runtime artifact source: `Remote` (the GitHub release) or
    /// `Local` (the bundled `dist/darner-patched.flx` from the local
    /// build). Config-as-data: the lockfile field, not an env var.
    pub runtime_artifact_source: RuntimeArtifactSource,
}

/// Where the launcher gets the patched Darner runtime from. The
/// default is `Auto`: prefer the bundled local artifact if it exists,
/// else download from the remote release. The user can pin it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum RuntimeArtifactSource {
    /// Prefer the local `dist/darner-patched.flx` if it exists, else
    /// download from the remote release.
    #[default]
    Auto,
    /// ALWAYS use the local bundled artifact (the local testing mode).
    Local,
    /// ALWAYS download from the GitHub release (the production mode).
    Remote,
}

impl Default for DarnerConfig {
    fn default() -> Self {
        let base_projects = directories::BaseDirs::new()
            .map(|b| b.home_dir().join("projects"))
            .unwrap_or_else(|| PathBuf::from("projects"));
        Self {
            repo_url: default_darner_repo().to_string(),
            darner_dir: base_projects.join("darner"),
            darner_exe_path: None,
            darner_home: None,
            release_tag: "pending".to_string(),
            prompts_mode: "auto".to_string(),
            pipeline_workers: None,
            texture_room_percent: None,
            use_prebuilt_release: true,
            runtime_artifact_source: RuntimeArtifactSource::Auto,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct XMemConfig {
    pub repo_url: String,
    pub xmem_dir: PathBuf,
    pub keep_free_mb: u32,
    pub preset: String,
}

impl Default for XMemConfig {
    fn default() -> Self {
        let base_projects = directories::BaseDirs::new()
            .map(|b| b.home_dir().join("projects"))
            .unwrap_or_else(|| PathBuf::from("projects"));
        Self {
            repo_url: default_xmem_repo().to_string(),
            xmem_dir: base_projects.join("victory-xmem"),
            keep_free_mb: 8192,
            preset: "high".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceLayerConfig {
    pub repo_url: String,
    pub mirror_urls: Vec<String>,
    pub source_dir: PathBuf,
    pub build_script_rel: String,
    pub play_script_rel: String,
    pub runtime_exe_rel: String,
    pub build_jobs: u32,
}

impl Default for SourceLayerConfig {
    fn default() -> Self {
        let base_projects = directories::BaseDirs::new()
            .map(|b| b.home_dir().join("projects"))
            .unwrap_or_else(|| PathBuf::from("projects"));
        let default_jobs = std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(4).clamp(2, 16) as u32)
            .unwrap_or(8);
        Self {
            repo_url: default_darner_repo().to_string(),
            mirror_urls: Vec::new(),
            source_dir: base_projects.join("runtime-source"),
            build_script_rel: "scripts/build-nvidia.ps1".to_string(),
            play_script_rel: "scripts/play-nvidia.ps1".to_string(),
            runtime_exe_rel: "target/diag/runtime.exe".to_string(),
            build_jobs: default_jobs,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShaderAccelConfig {
    pub smart_boot_lock: bool,
    pub vault_cache_enabled: bool,
    pub direct_dxil_cli: Option<PathBuf>,
    pub lazy_pso_mode: bool,
}

impl Default for ShaderAccelConfig {
    fn default() -> Self {
        Self {
            smart_boot_lock: true,
            vault_cache_enabled: true,
            direct_dxil_cli: None,
            lazy_pso_mode: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustState {
    pub master_cert_sha256: String,
    pub rollout_epoch: u32,
    pub root_installed: bool,
}

impl Default for TrustState {
    fn default() -> Self {
        Self {
            master_cert_sha256: String::new(),
            rollout_epoch: 1,
            root_installed: false,
        }
    }
}

fn default_build_cache_dir() -> PathBuf {
    directories::BaseDirs::new()
        .map(|b| b.home_dir().join("projects").join("fitlixo-build"))
        .unwrap_or_else(|| PathBuf::from("fitlixo-build"))
}

fn default_ui_lang() -> String {
    "en".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FitLixoLockfile {
    pub schema_version: u32,
    pub studio_version: String,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default = "default_ui_lang")]
    pub ui_lang: String,
    pub active_runtime: RuntimeBackend,
    pub package_dir: Option<PathBuf>,
    pub package_exe_name: String,
    #[serde(default)]
    pub cache_root: Option<PathBuf>,
    #[serde(default = "default_build_cache_dir")]
    pub build_cache_dir: PathBuf,
    pub data_dir: PathBuf,
    pub active_profile: String,
    pub profiles: BTreeMap<String, LaunchProfile>,
    pub darner: DarnerConfig,
    pub xmem: XMemConfig,
    pub source_layer: SourceLayerConfig,
    pub shader_accel: ShaderAccelConfig,
    pub trust: TrustState,
    pub updated_at: DateTime<Utc>,
}

impl FitLixoLockfile {
    pub fn default_home_dir() -> PathBuf {
        if let Ok(override_home) = std::env::var("FITLIXO_HOME")
            && !override_home.trim().is_empty()
        {
            return PathBuf::from(override_home);
        }
        if let Some(base) = directories::BaseDirs::new() {
            return base.home_dir().join(".fitlixo");
        }
        PathBuf::from(".fitlixo")
    }

    pub fn default_path() -> PathBuf {
        Self::default_home_dir().join("fitlixo.lock.json")
    }

    pub fn new_default() -> Self {
        let base_projects = directories::BaseDirs::new()
            .map(|b| b.home_dir().join("projects"))
            .unwrap_or_else(|| PathBuf::from("projects"));

        Self {
            schema_version: LOCKFILE_SCHEMA_VERSION,
            studio_version: env!("CARGO_PKG_VERSION").to_string(),
            onboarding_completed: false,
            ui_lang: default_ui_lang(),
            active_runtime: RuntimeBackend::Darner,
            package_dir: None,
            package_exe_name: String::new(),
            cache_root: None,
            build_cache_dir: base_projects.join("fitlixo-build"),
            data_dir: base_projects.join("fitlixo-data"),
            active_profile: sv(sid::PROF_KEY_HIGH_REC).to_string(),
            profiles: LaunchProfile::default_presets(),
            darner: DarnerConfig::default(),
            xmem: XMemConfig::default(),
            source_layer: SourceLayerConfig::default(),
            shader_accel: ShaderAccelConfig::default(),
            trust: TrustState::default(),
            updated_at: Utc::now(),
        }
    }

    pub fn load(path: &Path) -> Result<Self, LockfileError> {
        let raw = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn load_or_default(path: &Path) -> Self {
        Self::load(path).unwrap_or_else(|_| Self::new_default())
    }

    pub fn save(&mut self, path: &Path) -> Result<(), LockfileError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        self.updated_at = Utc::now();
        let json = serde_json::to_string_pretty(self)?;
        let tmp_path = path.with_extension("json.tmp");
        std::fs::write(&tmp_path, json)?;
        std::fs::rename(&tmp_path, path)?;
        Ok(())
    }

    pub fn runtime_root(&self) -> PathBuf {
        if let Some(cache) = &self.cache_root {
            return cache.clone();
        }
        if let Some(pkg) = &self.package_dir {
            return pkg.join("fitlixo-cache");
        }
        self.build_cache_dir.clone()
    }

    /// Re-anchors every runtime binary, SDK, shader cache, save vault, source checkout,
    /// and Cargo build/temp directory inside `cache_root` (kept cleanly separated from `.git`
    /// checkouts so Darner's asset-policy check never triggers).
    pub fn bind_cache_root(&mut self, cache_root: &Path) {
        self.cache_root = Some(cache_root.to_path_buf());
        self.darner.darner_dir = cache_root.join("bin");
        self.darner.darner_exe_path = None;
        self.darner.darner_home = Some(cache_root.join("home"));
        self.xmem.xmem_dir = cache_root.join("victory-xmem");
        self.source_layer.source_dir = cache_root.join("src-checkout");
        self.data_dir = cache_root.join("data");
        self.build_cache_dir = cache_root.join("build");
    }

    /// Sets the game directory and automatically initializes `<game_dir>/fitlixo-cache`
    /// unless the user already selected an explicit custom cache root (e.g. a fast SSD).
    pub fn bind_runtime_under_game_dir(&mut self, game_dir: &Path) {
        self.package_dir = Some(game_dir.to_path_buf());
        if self.cache_root.is_none() {
            self.bind_cache_root(&game_dir.join("fitlixo-cache"));
        }
    }

    pub fn active_profile_cfg(&self) -> LaunchProfile {
        self.profiles
            .get(&self.active_profile)
            .cloned()
            .unwrap_or_else(LaunchProfile::recommended_tier)
    }

    pub fn import_legacy_ini(&mut self, ini_path: &Path) -> Result<bool, LockfileError> {
        if !ini_path.exists() {
            return Ok(false);
        }
        let content = std::fs::read_to_string(ini_path)?;
        let mut changed = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let val = v.trim();
                if val.is_empty() {
                    continue;
                }
                match k.trim() {
                    "game_dir" | "package_dir" => {
                        self.package_dir = Some(PathBuf::from(val));
                        changed = true;
                    }
                    "source_dir" => {
                        self.source_layer.source_dir = PathBuf::from(val);
                        changed = true;
                    }
                    "data_dir" => {
                        self.data_dir = PathBuf::from(val);
                        changed = true;
                    }
                    _ => {}
                }
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lockfile_roundtrip_and_ini_import() {
        let dir = std::env::temp_dir().join(format!("fitlixo-lock-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lock_path = dir.join("fitlixo.lock.json");

        let mut lock = FitLixoLockfile::new_default();
        lock.package_dir = Some(PathBuf::from(r"D:\Packages\TitleA"));
        lock.package_exe_name = "title.exe".to_string();
        lock.save(&lock_path).unwrap();

        let loaded = FitLixoLockfile::load(&lock_path).unwrap();
        assert_eq!(loaded.schema_version, LOCKFILE_SCHEMA_VERSION);
        assert_eq!(
            loaded.package_dir,
            Some(PathBuf::from(r"D:\Packages\TitleA"))
        );
        assert_eq!(loaded.active_runtime, RuntimeBackend::Darner);

        let ini_path = dir.join("legacy.ini");
        std::fs::write(&ini_path, "package_dir=C:\\Games\\Pkg\ndata_dir=C:\\Data\n").unwrap();
        let mut imported = FitLixoLockfile::new_default();
        assert!(imported.import_legacy_ini(&ini_path).unwrap());
        assert_eq!(imported.package_dir, Some(PathBuf::from(r"C:\Games\Pkg")));

        let mut bound = FitLixoLockfile::new_default();
        bound.bind_runtime_under_game_dir(Path::new(r"D:\Games\MyTitle"));
        let expected_rt = Path::new(r"D:\Games\MyTitle").join("fitlixo-cache");
        assert_eq!(bound.runtime_root(), expected_rt);
        assert_eq!(bound.darner.darner_dir, expected_rt.join("bin"));
        assert_eq!(bound.darner.darner_home, Some(expected_rt.join("home")));
        assert_eq!(bound.xmem.xmem_dir, expected_rt.join("victory-xmem"));
        assert_eq!(
            bound.source_layer.source_dir,
            expected_rt.join("src-checkout")
        );
        assert_eq!(bound.data_dir, expected_rt.join("data"));
        assert_eq!(bound.build_cache_dir, expected_rt.join("build"));

        bound.bind_cache_root(Path::new(r"Z:\FastSsdCache"));
        assert_eq!(bound.package_dir, Some(PathBuf::from(r"D:\Games\MyTitle")));
        assert_eq!(bound.runtime_root(), PathBuf::from(r"Z:\FastSsdCache"));
        assert_eq!(
            bound.darner.darner_home,
            Some(Path::new(r"Z:\FastSsdCache").join("home"))
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
