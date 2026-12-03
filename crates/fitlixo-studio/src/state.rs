use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use fitlixo_core::adapters::OsCommandExecutor;
use fitlixo_core::domain::bindings::KeyBindings;
use fitlixo_core::domain::f1_settings::{F1Preset, F1Settings};
use fitlixo_core::domain::lockfile::{
    FitLixoLockfile, RuntimeBackend, default_darner_repo, default_xmem_repo,
};
use fitlixo_core::domain::math_accel::PrepManifest;
use fitlixo_core::domain::string_vault::{sid, sv};
use fitlixo_core::services::darner_service::{self, DarnerSdkStatus};
use fitlixo_core::services::git_service::{self, RepoStatus};
use fitlixo_core::services::package_validator::{PackageValidation, validate_package_dir};
use fitlixo_core::services::provisioner::{
    self, DependencyStatus, ProvisionProgressUpdate, inspect_dependencies, resolve_darner_home,
};
use fitlixo_core::services::rig_doctor::{RigDoctorReport, kill_running_runtimes, run_rig_doctor};
use fitlixo_core::services::saves_manager::{backup_saves, latest_log_file, summarize_frame_times};
use fitlixo_core::services::shader_recompiler::{
    self, ShaderProgressUpdate, ShaderRecompileReport, compute_profile_robdd_hash,
};
use fitlixo_core::services::updater_service::{self, UpdateCheckResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Dashboard,
    Config,
    Updates,
    Tools,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSubTab {
    Picture,
    Lighting,
    Memory,
    FrameGen,
    DisplayStats,
    ControlsBindings,
    Advanced,
    LaunchProfiles,
}

#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderTarget {
    PackageDir,
    CacheRoot,
    DarnerDir,
    DarnerHome,
    DataDir,
    BuildCacheDir,
}

pub enum BgEvent {
    Log(String),
    FolderPicked(FolderTarget, PathBuf),
    RigDoctor(RigDoctorReport),
    SourceRepoStatus(RepoStatus),
    RepoProbes {
        darner: Result<String, String>,
        xmem: Result<String, String>,
    },
    InstallProgress(ProvisionProgressUpdate),
    DepsProvisioned {
        res: Result<(), String>,
        release_tag: Option<String>,
        darner_exe: Option<PathBuf>,
    },
    ShaderProgress(ShaderProgressUpdate),
    ShaderFinished(Result<ShaderRecompileReport, String>),
    DarnerVersion(String),
    StudioUpdate(Result<UpdateCheckResult, String>),
    TaskFinished(String),
}

pub struct AppState {
    pub wizard_active: bool,
    pub wizard_step: u8,
    pub wizard_config_page: u8,
    pub wizard_build_from_source: bool,
    pub wizard_include_mfg: bool,
    pub wizard_run_darner_preload: bool,
    pub active_tab: NavSection,
    pub config_subtab: ConfigSubTab,
    pub config_picture_page: u8,
    pub lockfile: FitLixoLockfile,
    pub f1_settings: F1Settings,
    pub key_bindings: KeyBindings,
    pub lock_path: PathBuf,
    pub rig: RigDoctorReport,
    pub pkg_validation: Option<PackageValidation>,
    pub darner_sdk: DarnerSdkStatus,
    pub deps_status: DependencyStatus,
    pub source_repo: RepoStatus,
    pub darner_repo_probe: Option<Result<String, String>>,
    pub xmem_repo_probe: Option<Result<String, String>>,
    pub install_progress: Option<ProvisionProgressUpdate>,
    pub install_cancel: Arc<AtomicBool>,
    pub operation_started_at: Option<Instant>,
    pub shader_progress: Option<ShaderProgressUpdate>,
    pub shader_report: Option<Result<ShaderRecompileReport, String>>,
    pub boot_certified: bool,
    pub studio_update: Option<Result<UpdateCheckResult, String>>,
    pub logs: Vec<String>,
    pub console_open: bool,
    pub busy: bool,
    pub rx: Receiver<BgEvent>,
    pub tx: Sender<BgEvent>,
}

impl AppState {
    pub fn new() -> Self {
        let exec = OsCommandExecutor;
        let lock_path = FitLixoLockfile::default_path();
        let mut lockfile = FitLixoLockfile::load_or_default(&lock_path);
        const LEGACY_DARNER_URL_SHA256: &str =
            "7af7dc31e55e52d2b067d3fd13731e36f4571eb2cac20e98a75d49d9cfd936ea";
        const LEGACY_XMEM_URL_SHA256: &str =
            "f138ba045397e1f9eeed362c1a449f8c7e864aa0da92b887ed49f29fc4b713b8";
        if lockfile.darner.repo_url.trim().is_empty()
            || updater_service::sha256_bytes(lockfile.darner.repo_url.trim().as_bytes())
                == LEGACY_DARNER_URL_SHA256
        {
            lockfile.darner.repo_url = default_darner_repo().to_string();
        }
        if lockfile.xmem.repo_url.trim().is_empty()
            || updater_service::sha256_bytes(lockfile.xmem.repo_url.trim().as_bytes())
                == LEGACY_XMEM_URL_SHA256
        {
            lockfile.xmem.repo_url = default_xmem_repo().to_string();
        }
        if updater_service::sha256_bytes(lockfile.source_layer.repo_url.trim().as_bytes())
            == LEGACY_DARNER_URL_SHA256
        {
            lockfile.source_layer.repo_url = default_darner_repo().to_string();
        }
        if let Some(pkg) = lockfile.package_dir.clone() {
            if lockfile.cache_root.is_none() {
                lockfile.cache_root = Some(pkg.join("fitlixo-cache"));
            }
            let root = lockfile.runtime_root();
            if lockfile.build_cache_dir.ends_with("fitlixo-build") {
                lockfile.build_cache_dir = root.join("build");
            }
            if lockfile.darner.darner_home.is_none() {
                lockfile.darner.darner_home = Some(root.join("home"));
            }
        }
        let darner_cfg_path =
            F1Settings::darner_settings_path(lockfile.darner.darner_home.as_deref());
        let f1_settings = F1Settings::load_from_file(&darner_cfg_path);
        let bindings_path = KeyBindings::default_path(lockfile.darner.darner_home.as_deref());
        let key_bindings = KeyBindings::load_from_file(&bindings_path);
        let rig = run_rig_doctor(&exec);
        let pkg_validation = lockfile.package_dir.as_deref().map(validate_package_dir);
        let darner_exe = lockfile
            .darner
            .darner_exe_path
            .clone()
            .unwrap_or_else(|| lockfile.darner.darner_dir.join("darner.exe"));
        let darner_sdk = darner_service::check_darner_status(&darner_exe);
        let deps_status = inspect_dependencies(&lockfile);
        let source_repo = git_service::inspect_repo(&exec, &lockfile.source_layer.source_dir);
        let boot_certified = Self::check_boot_cert(&lockfile);
        let (tx, rx) = mpsc::channel();

        let wizard_active = !lockfile.onboarding_completed;
        let recommend_mfg =
            rig.cuda_uma.gpu_name.contains("RTX 20") || rig.cuda_uma.gpu_name.contains("RTX 30");

        Self {
            wizard_active,
            wizard_step: 1,
            wizard_config_page: 0,
            wizard_build_from_source: false,
            wizard_include_mfg: recommend_mfg,
            wizard_run_darner_preload: true,
            active_tab: NavSection::Dashboard,
            config_subtab: ConfigSubTab::Picture,
            config_picture_page: 0,
            lockfile,
            f1_settings,
            key_bindings,
            lock_path: lock_path.clone(),
            rig,
            pkg_validation,
            darner_sdk,
            deps_status,
            source_repo,
            darner_repo_probe: None,
            xmem_repo_probe: None,
            install_progress: None,
            install_cancel: Arc::new(AtomicBool::new(false)),
            operation_started_at: None,
            shader_progress: None,
            shader_report: None,
            boot_certified,
            studio_update: None,
            logs: vec![
                format!("FitLixo Studio v{} ready.", env!("CARGO_PKG_VERSION")),
                format!("Lockfile: {}", lock_path.display()),
            ],
            console_open: false,
            busy: false,
            rx,
            tx,
        }
    }

    pub fn profile_robdd_hash(lock: &FitLixoLockfile) -> u64 {
        compute_profile_robdd_hash(lock)
    }

    pub fn check_boot_cert(lock: &FitLixoLockfile) -> bool {
        if !lock.shader_accel.smart_boot_lock {
            return false;
        }
        let Some(pkg_dir) = &lock.package_dir else {
            return false;
        };
        if lock.package_exe_name.is_empty() {
            return false;
        }
        let pkg_exe = pkg_dir.join(&lock.package_exe_name);
        let rt_exe = match lock.active_runtime {
            RuntimeBackend::Darner => lock
                .darner
                .darner_exe_path
                .clone()
                .unwrap_or_else(|| lock.darner.darner_dir.join("darner.exe")),
            RuntimeBackend::XMem => lock.xmem.xmem_dir.join("run.sh"),
            RuntimeBackend::SourceLayer => lock
                .source_layer
                .source_dir
                .join(&lock.source_layer.runtime_exe_rel),
        };
        let manifest_path = PrepManifest::default_path(&FitLixoLockfile::default_home_dir());
        let Some(manifest) = PrepManifest::load(&manifest_path) else {
            return false;
        };
        manifest.is_certified_up_to_date(
            lock.active_runtime,
            &rt_exe,
            &pkg_exe,
            Self::profile_robdd_hash(lock),
        )
    }

    pub fn refresh_local_status(&mut self) {
        let exec = OsCommandExecutor;
        self.pkg_validation = self
            .lockfile
            .package_dir
            .as_deref()
            .map(validate_package_dir);
        let darner_exe = self
            .lockfile
            .darner
            .darner_exe_path
            .clone()
            .unwrap_or_else(|| self.lockfile.darner.darner_dir.join("darner.exe"));
        self.darner_sdk = darner_service::check_darner_status(&darner_exe);
        self.deps_status = inspect_dependencies(&self.lockfile);
        self.source_repo = git_service::inspect_repo(&exec, &self.lockfile.source_layer.source_dir);
        self.boot_certified = Self::check_boot_cert(&self.lockfile);
    }

    pub fn save_lock(&mut self) {
        if let Err(e) = self.lockfile.save(&self.lock_path) {
            self.push_log(format!("[-] Failed to save lockfile: {e}"));
        } else {
            self.refresh_local_status();
        }
    }

    pub fn save_f1_settings(&mut self) {
        let darner_path =
            F1Settings::darner_settings_path(self.lockfile.darner.darner_home.as_deref());
        if let Err(e) = self.f1_settings.save_to_file(&darner_path) {
            self.push_log(format!("[-] Failed to save F1 settings: {e}"));
        } else {
            self.push_log(format!(
                "[+] Synced F1 settings -> {}",
                darner_path.display()
            ));
        }
    }

    pub fn apply_f1_preset(&mut self, preset: F1Preset) {
        self.f1_settings.apply_preset(preset);
        self.save_f1_settings();
    }

    pub fn set_f1_value(&mut self, key: &str, value: &str) {
        self.f1_settings.set(key, value);
        self.save_f1_settings();
    }

    pub fn set_f1_preset(&mut self, preset: F1Preset) {
        self.apply_f1_preset(preset);
        let prof_key = match preset {
            F1Preset::Tier1MaxFps => sv(sid::PROF_KEY_COMPACT_UPSCALED),
            F1Preset::Low | F1Preset::Medium | F1Preset::High => sv(sid::PROF_KEY_HIGH_REC),
            F1Preset::VeryHigh | F1Preset::Max | F1Preset::Custom => sv(sid::PROF_KEY_HIGH_ASYNC),
        };
        self.lockfile.active_profile = prof_key.to_string();
        self.save_lock();
    }

    pub fn reset_f1_settings(&mut self) {
        self.f1_settings = F1Settings::default();
        self.save_f1_settings();
        self.push_log("[+] Reset all F1 settings to defaults.");
    }

    pub fn push_log(&mut self, line: impl Into<String>) {
        let msg = line.into();
        println!("{msg}");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        self.logs.push(msg);
        if self.logs.len() > 250 {
            let drain = self.logs.len() - 250;
            self.logs.drain(0..drain);
        }
    }

    pub fn apply_mirror_from_clipboard(&mut self, target: RuntimeBackend, clip: Option<String>) {
        let Some(raw) = clip else {
            self.push_log("[!] Clipboard is empty — copy a Git repository or mirror URL first.");
            return;
        };
        let url = raw.trim();
        if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("git@")) {
            self.push_log(format!("[!] Clipboard text is not a valid Git URL: {url}"));
            return;
        }
        match target {
            RuntimeBackend::Darner => {
                self.lockfile.darner.repo_url = url.to_string();
                self.darner_repo_probe = None;
                self.push_log(format!("[+] Updated Darner repo/mirror -> {url}"));
            }
            RuntimeBackend::XMem => {
                self.lockfile.xmem.repo_url = url.to_string();
                self.xmem_repo_probe = None;
                self.push_log(format!("[+] Updated VIctory-xmem repo/mirror -> {url}"));
            }
            RuntimeBackend::SourceLayer => {
                if !self.lockfile.source_layer.repo_url.is_empty()
                    && self.lockfile.source_layer.repo_url != url
                    && !self
                        .lockfile
                        .source_layer
                        .mirror_urls
                        .iter()
                        .any(|m| m == url)
                {
                    self.lockfile
                        .source_layer
                        .mirror_urls
                        .push(self.lockfile.source_layer.repo_url.clone());
                }
                self.lockfile.source_layer.repo_url = url.to_string();
                self.push_log(format!("[+] Updated SourceLayer repo/mirror -> {url}"));
            }
        }
        self.save_lock();
    }

    pub fn reset_default_repos(&mut self) {
        self.lockfile.darner.repo_url = default_darner_repo().to_string();
        self.lockfile.xmem.repo_url = default_xmem_repo().to_string();
        self.darner_repo_probe = None;
        self.xmem_repo_probe = None;
        self.save_lock();
        self.push_log("[+] Restored default upstream repositories.");
    }

    pub fn complete_onboarding_and_unlock(&mut self, launch_immediately: bool) {
        self.lockfile.onboarding_completed = true;
        self.wizard_active = false;
        self.active_tab = NavSection::Dashboard;
        self.save_lock();
        self.push_log("[+] Onboarding completed — FitLixo Studio unlocked!");
        if launch_immediately {
            self.launch_runtime(false);
        }
    }

    pub fn reopen_wizard(&mut self, step: u8) {
        self.wizard_active = true;
        self.wizard_step = step.clamp(1, 6);
    }

    pub fn cancel_active_operation(&mut self) {
        if self.busy {
            self.install_cancel.store(true, Ordering::Relaxed);
            let _ = kill_running_runtimes(&OsCommandExecutor);
            self.push_log("[!] Cancellation requested — terminating active worker...");
        }
    }

    pub fn can_advance_wizard_step(&self, step: u8) -> (bool, &'static str) {
        if self.busy {
            return (false, "Wait for active operation or cancel first");
        }
        match step {
            1 => (true, ""),
            2 => {
                if self.pkg_validation.as_ref().is_some_and(|v| v.is_valid) {
                    (true, "")
                } else {
                    (false, "Select a valid game directory first")
                }
            }
            3 => {
                let d_url = self.lockfile.darner.repo_url.trim();
                let using_embedded = d_url.is_empty() || d_url == default_darner_repo();
                if using_embedded || self.darner_repo_probe.as_ref().is_some_and(|r| r.is_ok()) {
                    (true, "")
                } else {
                    (false, "Click Probe Mirrors to verify custom mirror URL")
                }
            }
            4 => (true, ""),
            5 => {
                if self.deps_status.core_ready_for_darner() {
                    (true, "")
                } else {
                    (false, "Install required dependencies first")
                }
            }
            6 => {
                if self.boot_certified || self.shader_report.as_ref().is_some_and(|r| r.is_ok()) {
                    (true, "")
                } else {
                    (false, "Prepare shader cache before finishing")
                }
            }
            _ => (true, ""),
        }
    }

    pub fn elapsed_secs(&self) -> u64 {
        self.operation_started_at
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0)
    }

    pub fn poll_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(ev) = self.rx.try_recv() {
            changed = true;
            match ev {
                BgEvent::Log(msg) => self.push_log(msg),
                BgEvent::FolderPicked(target, path) => {
                    match target {
                        FolderTarget::PackageDir => {
                            let val = validate_package_dir(&path);
                            self.lockfile.bind_runtime_under_game_dir(&val.dir);
                            let rt_root = self.lockfile.runtime_root();
                            let _ = std::fs::create_dir_all(&rt_root);
                            let _ = std::fs::create_dir_all(&self.lockfile.data_dir);
                            let _ = std::fs::create_dir_all(&self.lockfile.build_cache_dir);
                            if let Some(ref home) = self.lockfile.darner.darner_home {
                                let _ = std::fs::create_dir_all(home);
                            }
                            if let Some(exe) = &val.exe_name {
                                self.lockfile.package_exe_name = exe.clone();
                            }
                            self.save_f1_settings();
                            if val.is_valid {
                                self.push_log(format!(
                                    "[+] Game directory set: {} | Cache root: {}",
                                    val.dir.display(),
                                    rt_root.display()
                                ));
                            } else {
                                self.push_log(format!(
                                    "[!] Incomplete package at {}",
                                    val.dir.display()
                                ));
                            }
                        }
                        FolderTarget::CacheRoot => {
                            self.lockfile.bind_cache_root(&path);
                            let _ = std::fs::create_dir_all(&path);
                            let _ = std::fs::create_dir_all(&self.lockfile.darner.darner_dir);
                            let _ = std::fs::create_dir_all(&self.lockfile.data_dir);
                            let _ = std::fs::create_dir_all(&self.lockfile.build_cache_dir);
                            if let Some(ref home) = self.lockfile.darner.darner_home {
                                let _ = std::fs::create_dir_all(home);
                            }
                            self.save_f1_settings();
                            self.push_log(format!(
                                "[+] Unified cache & build workspace moved to {}",
                                path.display()
                            ));
                        }
                        FolderTarget::DarnerDir => {
                            self.lockfile.darner.darner_dir = path.clone();
                            self.lockfile.darner.darner_exe_path = None;
                            let _ = std::fs::create_dir_all(&path);
                            self.push_log(format!(
                                "[+] Runtime binaries dir set: {}",
                                path.display()
                            ));
                        }
                        FolderTarget::DarnerHome => {
                            self.lockfile.darner.darner_home = Some(path.clone());
                            let _ = std::fs::create_dir_all(&path);
                            self.save_f1_settings();
                            self.push_log(format!(
                                "[+] Shader cache & SDK home set: {}",
                                path.display()
                            ));
                        }
                        FolderTarget::BuildCacheDir => {
                            self.lockfile.build_cache_dir = path.clone();
                            let _ = std::fs::create_dir_all(&path);
                            self.push_log(format!(
                                "[+] Cargo build & temp cache set: {}",
                                path.display()
                            ));
                        }
                        FolderTarget::DataDir => {
                            self.lockfile.data_dir = path.clone();
                            let _ = std::fs::create_dir_all(&path);
                            self.push_log(format!("[+] Vault & saves dir set: {}", path.display()));
                        }
                    }
                    self.save_lock();
                }
                BgEvent::RigDoctor(report) => {
                    self.rig = report;
                    self.busy = false;
                    self.operation_started_at = None;
                    self.push_log("[+] Rig Doctor & CUDA UVA diagnostics refreshed.");
                }
                BgEvent::SourceRepoStatus(status) => {
                    self.source_repo = status;
                    self.busy = false;
                    self.operation_started_at = None;
                }
                BgEvent::RepoProbes { darner, xmem } => {
                    self.darner_repo_probe = Some(darner);
                    self.xmem_repo_probe = Some(xmem);
                    self.busy = false;
                    self.operation_started_at = None;
                    self.push_log("[+] Completed live repository health probes.");
                }
                BgEvent::InstallProgress(progress) => {
                    self.install_progress = Some(progress);
                }
                BgEvent::DepsProvisioned {
                    res,
                    release_tag,
                    darner_exe,
                } => {
                    if let Some(tag) = release_tag {
                        self.lockfile.darner.release_tag = tag;
                    }
                    if let Some(exe) = darner_exe {
                        self.lockfile.darner.darner_exe_path = Some(exe);
                    }
                    self.save_lock();
                    self.busy = false;
                    self.operation_started_at = None;
                    self.install_cancel.store(false, Ordering::Relaxed);
                    match res {
                        Ok(()) => {
                            self.install_progress = Some(ProvisionProgressUpdate {
                                stage_idx: 5,
                                stage_total: 5,
                                stage_label: "Verified".to_string(),
                                detail: "Runtime and SDK components are ready.".to_string(),
                                ratio: 1.0,
                            });
                            self.push_log("[+] All runtime & SDK dependencies provisioned.");
                        }
                        Err(e) => {
                            self.install_progress = None;
                            self.push_log(format!("[-] Provisioning failed: {e}"));
                        }
                    }
                }
                BgEvent::ShaderProgress(progress) => {
                    self.shader_progress = Some(progress);
                }
                BgEvent::ShaderFinished(res) => {
                    self.busy = false;
                    self.operation_started_at = None;
                    match &res {
                        Ok(rep) => {
                            self.save_f1_settings();
                            self.save_lock();
                            self.push_log(format!(
                                "[+] Shader cache ready in {} ms ({} files, {} indexed).",
                                rep.elapsed_ms, rep.artifacts_scanned, rep.total_vault_entries,
                            ));
                        }
                        Err(e) => self.push_log(format!("[-] Shader preparation failed: {e}")),
                    }
                    self.shader_report = Some(res);
                }
                BgEvent::DarnerVersion(tag) => {
                    self.lockfile.darner.release_tag = tag.clone();
                    self.save_lock();
                    self.busy = false;
                    self.operation_started_at = None;
                    self.push_log(format!("[+] Darner release {tag} ready."));
                }
                BgEvent::StudioUpdate(res) => {
                    self.studio_update = Some(res);
                    self.busy = false;
                    self.operation_started_at = None;
                }
                BgEvent::TaskFinished(msg) => {
                    self.busy = false;
                    self.operation_started_at = None;
                    self.refresh_local_status();
                    self.push_log(msg);
                }
            }
        }
        changed
    }

    pub fn pick_folder_async(&self, target: FolderTarget) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                let _ = tx.send(BgEvent::FolderPicked(target, folder));
            }
        });
    }

    pub fn run_rig_doctor_async(&mut self) {
        self.busy = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let exec = OsCommandExecutor;
            let report = run_rig_doctor(&exec);
            let _ = tx.send(BgEvent::RigDoctor(report));
        });
    }

    pub fn probe_upstream_repos_async(&mut self) {
        self.busy = true;
        let darner_url = self.lockfile.darner.repo_url.clone();
        let xmem_url = self.lockfile.xmem.repo_url.clone();
        let tx = self.tx.clone();
        self.push_log("[*] Verifying embedded encrypted source vaults & optional mirrors...");
        std::thread::spawn(move || {
            use fitlixo_core::domain::encrypted_blob::{
                DARNER_SOURCE_BLOB, XMEM_SOURCE_BLOB, verify_embedded_source_digest,
            };
            let exec = OsCommandExecutor;
            let darner =
                if darner_url.trim().is_empty() || darner_url.trim() == default_darner_repo() {
                    verify_embedded_source_digest(DARNER_SOURCE_BLOB)
                        .map(|h| format!("embedded-flx ({h})"))
                } else {
                    git_service::probe_repo_url(&exec, &darner_url)
                };
            let xmem = if xmem_url.trim().is_empty() || xmem_url.trim() == default_xmem_repo() {
                verify_embedded_source_digest(XMEM_SOURCE_BLOB)
                    .map(|h| format!("embedded-flx ({h})"))
            } else {
                git_service::probe_repo_url(&exec, &xmem_url)
            };
            let _ = tx.send(BgEvent::RepoProbes { darner, xmem });
        });
    }

    pub fn provision_all_deps_async(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.operation_started_at = Some(Instant::now());
        self.install_cancel.store(false, Ordering::Relaxed);
        self.install_progress = Some(ProvisionProgressUpdate {
            stage_idx: 1,
            stage_total: if self.wizard_include_mfg { 5 } else { 4 },
            stage_label: if self.wizard_build_from_source {
                "Source & Cargo Build".to_string()
            } else {
                "Runtime Release".to_string()
            },
            detail: "Initializing runtime workspace...".to_string(),
            ratio: 0.02,
        });
        self.save_f1_settings();
        let mut lock = self.lockfile.clone();
        let build_from_source = self.wizard_build_from_source;
        let include_mfg = self.wizard_include_mfg;
        let cancel = self.install_cancel.clone();
        let tx = self.tx.clone();
        self.push_log(
            "[*] Starting integrated runtime + SDK provisioning (Agility, Streamline/DLSS, FSR3)...",
        );

        std::thread::spawn(move || {
            let tx_log = tx.clone();
            let mut log_fn = |line: String| {
                let _ = tx_log.send(BgEvent::Log(line));
            };
            let tx_prog = tx.clone();
            let mut prog_fn = |update: ProvisionProgressUpdate| {
                let _ = tx_prog.send(BgEvent::InstallProgress(update));
            };
            let res = provisioner::provision_full_stack(
                &mut lock,
                build_from_source,
                include_mfg,
                &cancel,
                &mut log_fn,
                &mut prog_fn,
            );
            let _ = tx.send(BgEvent::DepsProvisioned {
                res,
                release_tag: Some(lock.darner.release_tag),
                darner_exe: lock.darner.darner_exe_path,
            });
        });
    }

    pub fn run_shader_recompilation_async(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.operation_started_at = Some(Instant::now());
        self.install_cancel.store(false, Ordering::Relaxed);
        self.shader_report = None;
        let mut lock = self.lockfile.clone();
        let mut f1 = self.f1_settings.clone();
        let phys_mb = self.rig.avail_phys_mb;
        let commit_mb = self.rig.avail_commit_mb;
        let run_darner_preload = self.wizard_run_darner_preload;
        let darner_home = resolve_darner_home(&lock);
        let cancel = self.install_cancel.clone();
        let tx = self.tx.clone();
        self.push_log("[*] Starting shader cache & boot preparation...");

        std::thread::spawn(move || {
            let tx_prog = tx.clone();
            let mut res = shader_recompiler::run_fast_shader_recompilation(
                &mut lock,
                &mut f1,
                phys_mb,
                commit_mb,
                |update| {
                    let _ = tx_prog.send(BgEvent::ShaderProgress(update));
                },
            );

            if res.is_ok()
                && run_darner_preload
                && let Some(pkg_dir) = lock.package_dir.as_deref()
            {
                let darner_exe = lock
                    .darner
                    .darner_exe_path
                    .clone()
                    .unwrap_or_else(|| lock.darner.darner_dir.join("darner.exe"));
                let workers = res.as_ref().map(|r| r.recommended_workers).unwrap_or(4);
                if darner_exe.exists() {
                    let tx_p = tx.clone();
                    let tx_l = tx.clone();
                    if let Err(e) = shader_recompiler::run_darner_headless_preload(
                        &darner_exe,
                        pkg_dir,
                        workers,
                        Some(&darner_home),
                        &cancel,
                        |u| {
                            let _ = tx_p.send(BgEvent::ShaderProgress(u));
                        },
                        |l| {
                            let _ = tx_l.send(BgEvent::Log(l));
                        },
                    ) {
                        let _ = tx.send(BgEvent::Log(format!(
                            "[-] Darner shader preload failed: {e}"
                        )));
                        res = Err(e);
                    }
                } else {
                    let err_msg = format!(
                        "Runtime executable not found at {} — install dependencies first.",
                        darner_exe.display()
                    );
                    let _ = tx.send(BgEvent::Log(format!("[-] {err_msg}")));
                    res = Err(err_msg);
                }
            } else if let Ok(rep) = &res {
                let _ = tx.send(BgEvent::ShaderProgress(ShaderProgressUpdate {
                    phase: "Shader cache & fast-boot preparation complete.".to_string(),
                    done: 1,
                    total: 1,
                    elapsed_ms: rep.elapsed_ms,
                    vault_entries: rep.total_vault_entries,
                    dxbc_containers_found: rep.dxbc_containers_found,
                }));
            }

            let _ = tx.send(BgEvent::ShaderFinished(res));
        });
    }

    pub fn launch_runtime(&mut self, dry_run: bool) {
        let Some(pkg_dir) = self.lockfile.package_dir.clone() else {
            self.push_log("[-] Set the package folder first in Tools & Setup.");
            return;
        };
        if self.lockfile.package_exe_name.is_empty() {
            self.push_log("[-] No executable detected in package folder.");
            return;
        }
        let pkg_exe = pkg_dir.join(&self.lockfile.package_exe_name);
        let mut profile = self.lockfile.active_profile_cfg();
        match self.f1_settings.get("DARNER_MENU_RES") {
            "720" => {
                profile.scaling_mode = fitlixo_core::domain::profile::ScalingMode::Fixed(720);
            }
            "1080" => {
                profile.scaling_mode = fitlixo_core::domain::profile::ScalingMode::Fixed(1080);
            }
            "1080to1440" => {
                profile.scaling_mode = fitlixo_core::domain::profile::ScalingMode::Fixed(1080);
            }
            "1440" => {
                profile.scaling_mode = fitlixo_core::domain::profile::ScalingMode::Fixed(1440);
            }
            "4k" => {
                profile.scaling_mode = fitlixo_core::domain::profile::ScalingMode::Fixed(2160);
            }
            _ => {}
        }
        if self.f1_settings.get("DARNER_FULLSCREEN") == "1" {
            profile.fullscreen = true;
        }
        let prompts_override = self.f1_settings.get("DARNER_PROMPTS").to_string();
        let skip_precompile = self.boot_certified && !dry_run;
        let runtime = self.lockfile.active_runtime;
        let mut darner_cfg = self.lockfile.darner.clone();
        if !prompts_override.is_empty() {
            darner_cfg.prompts_mode = prompts_override;
        }
        let src_cfg = self.lockfile.source_layer.clone();
        let tx = self.tx.clone();

        self.busy = true;
        self.operation_started_at = Some(Instant::now());
        std::thread::spawn(move || match runtime {
            RuntimeBackend::Darner => {
                use std::io::{BufRead, BufReader};
                use std::process::Stdio;
                let exe = darner_cfg
                    .darner_exe_path
                    .clone()
                    .unwrap_or_else(|| darner_cfg.darner_dir.join("darner.exe"));
                let (args, envs) = profile.build_darner_args(
                    &pkg_exe,
                    false,
                    darner_cfg.darner_home.as_deref(),
                    &darner_cfg.prompts_mode,
                    darner_cfg.pipeline_workers,
                    darner_cfg.texture_room_percent,
                );
                let _ = tx.send(BgEvent::Log(format!(
                    "[*] Darner (headless UI suppressed): {} {}",
                    exe.display(),
                    args.join(" ")
                )));
                if dry_run {
                    let _ = tx.send(BgEvent::TaskFinished(
                        "[+] Darner dry-run complete.".to_string(),
                    ));
                    return;
                }
                let tmp_dir = darner_cfg
                    .darner_home
                    .as_deref()
                    .and_then(|h| h.parent())
                    .map(|p| p.join("tmp"))
                    .unwrap_or_else(|| darner_cfg.darner_dir.join("tmp"));
                let _ = std::fs::create_dir_all(&tmp_dir);
                use fitlixo_core::services::ipc_telemetry::{DarnerIpcEvent, TelemetryServer};
                let telemetry = TelemetryServer::bind().ok();
                let mut cmd = Command::new(&exe);
                cmd.args(&args)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .env("DARNER_PRELOAD", "0")
                    .env("DARNER_KEEP_OLD_SHADERS", "1")
                    .env("TMP", &tmp_dir)
                    .env("TEMP", &tmp_dir);
                if let Some(ref srv) = telemetry {
                    let addr = srv.addr_string();
                    cmd.env("FITLIXO_TELEMETRY_ADDR", &addr);
                    let _ = tx.send(BgEvent::Log(format!(
                        "[ipc] Telemetry hook bound at {addr}"
                    )));
                }
                if skip_precompile {
                    cmd.env("DARNER_FIRST_START_PRELOAD", "0");
                }
                for (k, v) in envs {
                    cmd.env(k, v);
                }
                match cmd.spawn() {
                    Ok(mut child) => {
                        let tx_o = tx.clone();
                        let t1 = child.stdout.take().map(|out| {
                            std::thread::spawn(move || {
                                for line in BufReader::new(out).lines().map_while(Result::ok) {
                                    let _ = tx_o.send(BgEvent::Log(format!("[darner] {line}")));
                                }
                            })
                        });
                        let tx_e = tx.clone();
                        let t2 = child.stderr.take().map(|err| {
                            std::thread::spawn(move || {
                                for line in BufReader::new(err).lines().map_while(Result::ok) {
                                    let _ = tx_e.send(BgEvent::Log(format!("[darner err] {line}")));
                                }
                            })
                        });
                        let code = loop {
                            if let Some(ref srv) = telemetry {
                                while let Some(ev) = srv.try_recv() {
                                    if let DarnerIpcEvent::RuntimeState {
                                        stage,
                                        compact_profile,
                                        fps_limit,
                                    } = ev
                                    {
                                        let _ = tx.send(BgEvent::Log(format!(
                                            "[ipc] Runtime state: {stage} (compact={compact_profile}, fps_limit={fps_limit})"
                                        )));
                                    }
                                }
                            }
                            match child.try_wait() {
                                Ok(Some(st)) => break st.code().unwrap_or(-1),
                                Ok(None) => {
                                    std::thread::sleep(std::time::Duration::from_millis(120))
                                }
                                Err(_) => break -1,
                            }
                        };
                        if let Some(h) = t1 {
                            let _ = h.join();
                        }
                        if let Some(h) = t2 {
                            let _ = h.join();
                        }
                        if let Some(ref srv) = telemetry {
                            while let Some(ev) = srv.try_recv() {
                                if let DarnerIpcEvent::RuntimeState {
                                    stage,
                                    compact_profile,
                                    fps_limit,
                                } = ev
                                {
                                    let _ = tx.send(BgEvent::Log(format!(
                                        "[ipc] Runtime state: {stage} (compact={compact_profile}, fps_limit={fps_limit})"
                                    )));
                                }
                            }
                        }
                        let _ = tx.send(BgEvent::TaskFinished(format!(
                            "[+] Darner exited with code {code}"
                        )));
                    }
                    Err(e) => {
                        let _ = tx.send(BgEvent::TaskFinished(format!(
                            "[-] Failed to launch Darner: {e}"
                        )));
                    }
                }
            }
            RuntimeBackend::XMem => {
                let _ = tx.send(BgEvent::TaskFinished(
                    "[*] XMem targets Linux/Proton (./run.sh play); Windows uses CUDA UVA via Darner.".to_string(),
                ));
            }
            RuntimeBackend::SourceLayer => {
                let play_script = src_cfg.source_dir.join(&src_cfg.play_script_rel);
                let mut p = profile;
                if dry_run {
                    p.dry_run = true;
                }
                let line = p.build_powershell_command(&play_script, &pkg_exe, skip_precompile);
                let _ = tx.send(BgEvent::Log(format!("[*] SourceLayer: {line}")));
                if dry_run {
                    let _ = tx.send(BgEvent::TaskFinished(
                        "[+] SourceLayer dry-run complete.".to_string(),
                    ));
                    return;
                }
                match Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-Command",
                        &line,
                    ])
                    .current_dir(&src_cfg.source_dir)
                    .output()
                {
                    Ok(o) => {
                        let _ = tx.send(BgEvent::TaskFinished(format!(
                            "[+] SourceLayer exited with code {}",
                            o.status.code().unwrap_or(-1)
                        )));
                    }
                    Err(e) => {
                        let _ = tx.send(BgEvent::TaskFinished(format!(
                            "[-] Failed to launch SourceLayer: {e}"
                        )));
                    }
                }
            }
        });
    }

    pub fn launch_companion_hud(&mut self) {
        if let Ok(exe) = std::env::current_exe() {
            match Command::new(exe).arg("--overlay").spawn() {
                Ok(_) => self.push_log("[+] Opened Synthwave Companion Overlay HUD."),
                Err(e) => self.push_log(format!("[-] Failed opening Companion HUD: {e}")),
            }
        }
    }

    pub fn certify_smart_boot_now(&mut self) {
        let Some(pkg_dir) = &self.lockfile.package_dir else {
            self.push_log("[-] Set package_dir first.");
            return;
        };
        let pkg_exe = pkg_dir.join(&self.lockfile.package_exe_name);
        let rt_exe = match self.lockfile.active_runtime {
            RuntimeBackend::Darner => self
                .lockfile
                .darner
                .darner_exe_path
                .clone()
                .unwrap_or_else(|| self.lockfile.darner.darner_dir.join("darner.exe")),
            RuntimeBackend::XMem => self.lockfile.xmem.xmem_dir.join("run.sh"),
            RuntimeBackend::SourceLayer => self
                .lockfile
                .source_layer
                .source_dir
                .join(&self.lockfile.source_layer.runtime_exe_rel),
        };
        let hash = Self::profile_robdd_hash(&self.lockfile);
        if let Some(manifest) =
            PrepManifest::certify(self.lockfile.active_runtime, &rt_exe, &pkg_exe, hash)
        {
            let path = PrepManifest::default_path(&FitLixoLockfile::default_home_dir());
            if manifest.save(&path).is_ok() {
                self.boot_certified = true;
                self.push_log("[+] Fast boot lock certified.");
            }
        } else {
            self.push_log("[-] Cannot certify: runtime executable or package files missing.");
        }
    }

    pub fn kill_zombies(&mut self) {
        let exec = OsCommandExecutor;
        match kill_running_runtimes(&exec) {
            Ok(n) => {
                self.push_log(format!("[+] Terminated {n} running runtime process(es)."));
                self.rig.running_runtime_processes.clear();
            }
            Err(e) => self.push_log(format!("[-] Failed to terminate processes: {e}")),
        }
    }

    pub fn backup_saves_now(&mut self) {
        let dir = self.lockfile.data_dir.join("saves");
        match backup_saves(&dir) {
            Ok(b) => self.push_log(format!("[+] Saves backed up to: {}", b.display())),
            Err(e) => self.push_log(format!("[-] Backup failed: {e}")),
        }
    }

    pub fn inspect_latest_logs(&mut self) {
        let logs_dir = self.lockfile.data_dir.join("logs");
        if let Some(latest) = latest_log_file(&logs_dir) {
            self.push_log(format!("[*] Latest log: {}", latest.display()));
            for line in summarize_frame_times(&latest) {
                self.push_log(format!("    {line}"));
            }
        } else {
            self.push_log(format!("[!] No logs found in {}", logs_dir.display()));
        }
    }

    pub fn check_studio_updates_async(&mut self) {
        self.busy = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = updater_service::check_for_studio_update(env!("CARGO_PKG_VERSION"));
            let _ = tx.send(BgEvent::StudioUpdate(res));
        });
    }

    pub fn download_darner_async(&mut self) {
        self.busy = true;
        let dest = self.lockfile.darner.darner_dir.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(BgEvent::Log(
                "[*] Downloading latest Darner release from GitHub...".to_string(),
            ));
            match darner_service::download_darner_exe(&dest) {
                Ok((_, tag)) => {
                    let _ = tx.send(BgEvent::DarnerVersion(tag));
                }
                Err(e) => {
                    let _ = tx.send(BgEvent::TaskFinished(format!(
                        "[-] Darner download failed: {e}"
                    )));
                }
            }
        });
    }

    pub fn fetch_source_status_async(&mut self) {
        self.busy = true;
        let dir = self.lockfile.source_layer.source_dir.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let exec = OsCommandExecutor;
            match git_service::fetch_and_compare(&exec, &dir) {
                Ok(status) => {
                    let _ = tx.send(BgEvent::Log(format!(
                        "[+] SourceLayer HEAD {} ({} commits behind)",
                        status.head_short, status.commits_behind
                    )));
                    let _ = tx.send(BgEvent::SourceRepoStatus(status));
                }
                Err(e) => {
                    let _ = tx.send(BgEvent::TaskFinished(format!("[-] Fetch failed: {e}")));
                }
            }
        });
    }
}
