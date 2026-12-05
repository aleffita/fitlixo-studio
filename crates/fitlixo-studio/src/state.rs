use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use fitlixo_core::adapters::OsCommandExecutor;
use fitlixo_core::domain::bindings::KeyBindings;
use fitlixo_core::domain::coprocessor::CoprocDevice;
use fitlixo_core::domain::f1_settings::{F1Preset, F1Settings};
use fitlixo_core::domain::lockfile::{
    FitLixoLockfile, RuntimeBackend, default_darner_repo, default_xmem_repo,
};
use fitlixo_core::domain::math_accel::PrepManifest;
use fitlixo_core::domain::string_vault::{sid, sv};
use fitlixo_core::ports::NormAccelerator;
use fitlixo_core::services::darner_service::{self, DarnerSdkStatus};
use fitlixo_core::services::package_validator::{PackageValidation, validate_package_dir};
use fitlixo_core::services::precompile_pipeline::{
    self, HardwareCaps, PipelinePlan, ToolsetStatus,
};
use fitlixo_core::services::provisioner::{
    self, DependencyStatus, ProvisionProgressUpdate, inspect_dependencies, resolve_darner_home,
};
use fitlixo_core::services::rig_doctor::{RigDoctorReport, kill_running_runtimes, run_rig_doctor};
use fitlixo_core::services::saves_manager::{backup_saves, latest_log_file, summarize_frame_times};
use fitlixo_core::services::shader_recompiler::{
    self, ShaderProgressUpdate, ShaderRecompileReport, compute_profile_robdd_hash,
};
use fitlixo_core::services::updater_service::{self, UpdateCheckResult};

use crate::coproc_cuda::CudaFingerprintBatcher;
use crate::i18n::UiLang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Dashboard,
    Config,
    Updates,
    AutoTune,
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
    LocalRefreshed {
        pkg_validation: Option<PackageValidation>,
        darner_sdk: DarnerSdkStatus,
        deps_status: DependencyStatus,
        boot_certified: bool,
    },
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
    pub ui_lang: UiLang,
    pub wizard_active: bool,
    pub wizard_step: u8,
    pub wizard_config_page: u8,
    pub wizard_build_from_source: bool,
    pub runtime_artifact_source: crate::i18n::ArtifactSourceUi,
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
    /// The co-processor's worker (the secondary GPU's own thread), when the
    /// plan named one. The hot path holds only the ring handle it exposes.
    pub coproc: Option<fitlixo_core::services::coprocessor::Coprocessor>,
    /// The detected co-processor devices (`detect_devices`), reused for the
    /// pipeline view without a second `nvidia-smi`.
    pub coproc_devices: Vec<CoprocDevice>,
    /// The precompile pipeline view (Step 5): the hardware caps, the toolset
    /// status and the role plan, from the existing probes.
    pub hardware_caps: HardwareCaps,
    pub toolset_status: ToolsetStatus,
    pub pipeline_plan: Option<PipelinePlan>,
}

impl AppState {
    pub fn new() -> Self {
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
        let ui_lang = UiLang::from_code(&lockfile.ui_lang);
        let rig = RigDoctorReport {
            git_ok: false,
            cargo_ok: false,
            msvc_ok: false,
            windows_build: 0,
            is_windows_10: false,
            avail_phys_mb: 0,
            avail_commit_mb: 0,
            cuda_uma: fitlixo_core::services::cuda_uma::CudaUmaReport {
                cuda_driver_present: false,
                gpu_name: "Detecting GPU...".to_string(),
                compute_cap: "-".to_string(),
                vram_mb: 0,
                uva_interop_eligible: false,
                recommended_workers: 4,
                recommended_keep_free_mb: 2048,
            },
            recommended_texture_room_percent: 80,
            recommended_frame_gen: "Off",
            dxcache: None,
            running_runtime_processes: Vec::new(),
        };
        let pkg_validation = lockfile.package_dir.as_deref().map(validate_package_dir);
        let darner_exe = lockfile
            .darner
            .darner_exe_path
            .clone()
            .unwrap_or_else(|| lockfile.darner.darner_dir.join("darner.exe"));
        let darner_sdk = darner_service::check_darner_status(&darner_exe);
        let deps_status = DependencyStatus::default();
        let boot_certified = Self::check_boot_cert(&lockfile);
        let (tx, rx) = mpsc::channel();

        let wizard_active = !lockfile.onboarding_completed;
        let startup_logs = vec![
            format!(
                "[*] FitLixo Studio v{} initialized.",
                env!("CARGO_PKG_VERSION")
            ),
            format!("[*] Lockfile: {}", lock_path.display()),
            format!(
                "[*] Active Config: Preset={} | Res={} | DLSS={} | FrameGen={} | Lang={}",
                f1_settings.get("DARNER_MENU_PRESET"),
                f1_settings.get("DARNER_MENU_RES"),
                f1_settings.get("DARNER_MENU_DLSS"),
                f1_settings.get("DARNER_MENU_FRAMEGEN"),
                ui_lang.as_code()
            ),
            format!("[*] Cache Root: {}", lockfile.runtime_root().display()),
        ];
        for line in &startup_logs {
            println!("{line}");
        }
        let _ = std::io::Write::flush(&mut std::io::stdout());

        let hardware_caps = precompile_pipeline::caps_from_probe(&[], &rig.cuda_uma);
        let toolset_status = precompile_pipeline::toolset_from_probe(&rig.cuda_uma);
        let mut app = Self {
            ui_lang,
            wizard_active,
            wizard_step: 1,
            wizard_config_page: 0,
            wizard_build_from_source: false,
            runtime_artifact_source: crate::i18n::ArtifactSourceUi::Auto,
            wizard_include_mfg: false,
            wizard_run_darner_preload: true,
            active_tab: NavSection::Dashboard,
            config_subtab: ConfigSubTab::Picture,
            config_picture_page: 0,
            lockfile,
            f1_settings,
            key_bindings,
            lock_path,
            rig,
            pkg_validation,
            darner_sdk,
            deps_status,
            darner_repo_probe: None,
            xmem_repo_probe: None,
            install_progress: None,
            install_cancel: Arc::new(AtomicBool::new(false)),
            operation_started_at: None,
            shader_progress: None,
            shader_report: None,
            boot_certified,
            studio_update: None,
            logs: startup_logs,
            console_open: false,
            busy: false,
            rx,
            tx,
            coproc: None,
            coproc_devices: Vec::new(),
            hardware_caps,
            toolset_status,
            pipeline_plan: None,
        };
        app.refresh_local_status_async();
        app.run_rig_doctor_silent_async();
        app.start_coprocessor();
        app
    }

    /// Start the co-processor's worker when the plan names a second GPU: the
    /// worker owns the device for the whole session; the hot path's submits
    /// and drains never wait (the domain's ring). Idempotent at startup.
    pub fn start_coprocessor(&mut self) {
        use fitlixo_core::domain::coprocessor::CoprocPlan;
        let exec = OsCommandExecutor;
        let devices = fitlixo_core::services::runtime_config_service::detect_devices(&exec);
        self.coproc_devices = devices.clone();
        self.refresh_pipeline_view();
        let plan = CoprocPlan::build(&devices);
        let secondary = devices.iter().copied().find(|d| !d.is_primary);
        let Some(secondary) = secondary else {
            return;
        };
        if plan
            .device_for(fitlixo_core::domain::coprocessor::CoprocKind::WrappingFold64)
            .is_none()
        {
            return;
        }
        // The real backend: the CUDA adapter (u64 fold, detile and mip kernels).
        // Absent CUDA or embedded PTX: no co-processor
        // — the launcher computes inline, unchanged.
        if let Some(backend) =
            crate::coproc_cuda::CudaBackend::open(secondary.device_id, secondary.vram_mb)
        {
            if let Some(co) = fitlixo_core::services::coprocessor::Coprocessor::start(
                Box::new(backend),
                &plan,
                fitlixo_core::domain::coprocessor::RING_DEPTH,
            ) {
                self.push_log(format!(
                    "[+] Co-processor online: device {} ({} MiB) — the ring is live, the hot path never waits",
                    co.device_id(),
                    secondary.vram_mb
                ));
                self.coproc = Some(co);
            }
        }
    }

    /// Rebuild the Step-5 pipeline view from the existing probes: the stored
    /// device list and the CUDA UVA report. No new OS probe.
    pub fn refresh_pipeline_view(&mut self) {
        self.hardware_caps =
            precompile_pipeline::caps_from_probe(&self.coproc_devices, &self.rig.cuda_uma);
        self.toolset_status = precompile_pipeline::toolset_from_probe(&self.rig.cuda_uma);
        self.toolset_status.missing_for_full_pipeline =
            precompile_pipeline::check_toolset(&self.hardware_caps, &self.toolset_status);
        self.pipeline_plan = Some(precompile_pipeline::build_pipeline_plan(
            &self.hardware_caps.gpus,
        ));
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
        self.refresh_local_status_async();
    }

    pub fn refresh_local_status_async(&self) {
        let lock = self.lockfile.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let pkg_validation = lock.package_dir.as_deref().map(validate_package_dir);
            let darner_exe = lock
                .darner
                .darner_exe_path
                .clone()
                .unwrap_or_else(|| lock.darner.darner_dir.join("darner.exe"));
            let darner_sdk = darner_service::check_darner_status(&darner_exe);
            let deps_status = inspect_dependencies(&lock);
            let boot_certified = Self::check_boot_cert(&lock);
            let _ = tx.send(BgEvent::LocalRefreshed {
                pkg_validation,
                darner_sdk,
                deps_status,
                boot_certified,
            });
        });
    }

    pub fn set_ui_lang(&mut self, lang: UiLang) {
        self.ui_lang = lang;
        self.lockfile.ui_lang = lang.as_code().to_string();
        self.save_lock();
        self.push_log(format!("[*] UI language changed to {}", lang.as_code()));
    }

    pub fn save_lock(&mut self) {
        if let Err(e) = self.lockfile.save(&self.lock_path) {
            self.push_log(format!("[-] Failed to save lockfile: {e}"));
        } else {
            self.refresh_local_status_async();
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
                // Step 3 now verifies encrypted embedded source vaults & Boot Chain integrity.
                let invalid = matches!(self.darner_repo_probe, Some(Err(_)))
                    || matches!(self.xmem_repo_probe, Some(Err(_)));
                if invalid {
                    (false, "Vault cryptographic check failed")
                } else {
                    (true, "")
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
                    if !self.wizard_include_mfg
                        && (report.cuda_uma.gpu_name.contains("RTX 20")
                            || report.cuda_uma.gpu_name.contains("RTX 30"))
                    {
                        self.wizard_include_mfg = true;
                    }
                    self.rig = report;
                    self.refresh_pipeline_view();
                    self.busy = false;
                    self.operation_started_at = None;
                    self.push_log("[+] Rig Doctor & CUDA UVA diagnostics refreshed.");
                }
                BgEvent::LocalRefreshed {
                    pkg_validation,
                    darner_sdk,
                    deps_status,
                    boot_certified,
                } => {
                    self.pkg_validation = pkg_validation;
                    self.darner_sdk = darner_sdk;
                    self.deps_status = deps_status;
                    self.boot_certified = boot_certified;
                }
                BgEvent::RepoProbes { darner, xmem } => {
                    self.darner_repo_probe = Some(darner);
                    self.xmem_repo_probe = Some(xmem);
                    self.busy = false;
                    self.operation_started_at = None;
                    self.push_log("[+] Boot Chain & encrypted source vaults verified.");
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
                            self.push_log(format!(
                                "[+] Vault norma {:016x} over {} chunks ({}).",
                                rep.norma_scalar,
                                rep.norma_containers,
                                if rep.norma_accelerated {
                                    "co-processor fold"
                                } else {
                                    "CPU fold"
                                },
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

    pub fn run_rig_doctor_silent_async(&self) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let exec = OsCommandExecutor;
            let report = run_rig_doctor(&exec);
            let _ = tx.send(BgEvent::RigDoctor(report));
        });
    }

    pub fn run_rig_doctor_async(&mut self) {
        self.busy = true;
        self.run_rig_doctor_silent_async();
    }

    pub fn probe_upstream_repos_async(&mut self) {
        self.busy = true;
        let tx = self.tx.clone();
        self.push_log("[*] Verifying Boot Chain of Trust & encrypted embedded source vaults...");
        std::thread::spawn(move || {
            use fitlixo_core::domain::encrypted_blob::{
                DARNER_SOURCE_BLOB, KeyChainManifest, XMEM_SOURCE_BLOB, derive_epoch_kek,
                verify_embedded_source_digest,
            };
            let cert_json = include_str!("../../../certs/fitlixo-master.json");
            let chain_res = KeyChainManifest::embedded().and_then(|chain| {
                let head = chain.head_epoch();
                derive_epoch_kek(head, cert_json, &chain)?;
                Ok(head)
            });
            let darner = match (
                chain_res.as_ref(),
                verify_embedded_source_digest(DARNER_SOURCE_BLOB),
            ) {
                (Ok(head), Ok(h)) => Ok(format!("epoch-{head} ({h})")),
                (Err(e), _) => Err(e.clone()),
                (_, Err(e)) => Err(e),
            };
            let xmem = verify_embedded_source_digest(XMEM_SOURCE_BLOB)
                .map(|h| format!("sealed-xmem ({h})"));
            let _ = tx.send(BgEvent::RepoProbes { darner, xmem });
        });
    }

    pub fn provision_all_deps_async(&mut self) {
        if self.busy {
            return;
        }
        // The artifact source from the wizard Step 3 selector decides the
        // path: the local bundled artifact or the remote CI release.
        let build_from_source = false; // NEVER: the AOT is the build system's, not the launcher's
        let use_local_artifact =
            self.runtime_artifact_source == crate::i18n::ArtifactSourceUi::Local;
        self.busy = true;
        self.operation_started_at = Some(Instant::now());
        self.install_cancel.store(false, Ordering::Relaxed);
        self.install_progress = Some(ProvisionProgressUpdate {
            stage_idx: 1,
            stage_total: if self.wizard_include_mfg { 5 } else { 4 },
            stage_label: if use_local_artifact {
                "Local Bundled Release"
            } else {
                "Signed Patched Release"
            }
            .to_string(),
            detail: "Initializing runtime workspace...".to_string(),
            ratio: 0.02,
        });
        self.save_f1_settings();
        let mut lock = self.lockfile.clone();
        let include_mfg = self.wizard_include_mfg;
        let cancel = self.install_cancel.clone();
        let tx = self.tx.clone();
        self.push_log(if use_local_artifact {
            "[*] Starting runtime provisioning from the LOCAL bundled artifact (dist/darner-patched.flx)...".to_string()
        } else {
            "[*] Starting integrated runtime + SDK provisioning (Agility, Streamline/DLSS, FSR3)...".to_string()
        });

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
                use_local_artifact,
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
        // The runtime config artifact: written here, before the preload spawn —
        // the headless preload passes only its path (`DARNER_CONFIG`), so the
        // file must exist first (patch 0006 reads it; a missing file is a
        // hard error).
        match self.write_runtime_config_now() {
            Ok(path) => self.push_log(format!("[+] Runtime config written: {}", path.display())),
            Err(e) => {
                self.push_log(format!(
                    "[-] Runtime config write failed: {e} — not preloading."
                ));
                self.busy = false;
                self.operation_started_at = None;
                let _ = self.tx.send(BgEvent::TaskFinished(format!(
                    "[-] Shader preparation failed: {e}"
                )));
                return;
            }
        }
        // The deployed runtime must understand the config artifact (the
        // sentinel probe); a stale one is refreshed from the bundled artifact
        // (self-healing) or the spawn is refused with the deploy instruction.
        let use_local = self.runtime_artifact_source == crate::i18n::ArtifactSourceUi::Local;
        {
            let mut contract_logs = Vec::new();
            let mut log_fn = |line: String| {
                contract_logs.push(line);
            };
            let contract =
                provisioner::ensure_runtime_contract(&self.lockfile, use_local, &mut log_fn);
            for line in contract_logs {
                self.push_log(line);
            }
            if let Err(e) = contract {
                self.push_log(format!("[-] {e}"));
                self.busy = false;
                self.operation_started_at = None;
                let _ = self.tx.send(BgEvent::TaskFinished(format!(
                    "[-] Shader preparation failed: {e}"
                )));
                return;
            }
        }

        let app_coproc_ring = self.coproc.as_ref().map(|co| co.ring().clone());
        std::thread::spawn(move || {
            let tx_prog = tx.clone();
            // The vault scan's file hashing runs on the co-processor when one is
            // online; the CPU path is the exact fallback.
            let accelerator = app_coproc_ring
                .as_ref()
                .map(|ring| CudaFingerprintBatcher::new(ring.clone()));
            let mut res = shader_recompiler::run_fast_shader_recompilation(
                &mut lock,
                &mut f1,
                phys_mb,
                commit_mb,
                accelerator.as_ref().map(|b| b as &dyn NormAccelerator),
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

    /// The launch profile as the F1 settings currently choose it (the
    /// resolution and the fullscreen the wizard/F1 menu hold). Shared by the
    /// game launch and the runtime-config write, so both describe the SAME
    /// choice.
    pub fn current_launch_profile(&self) -> fitlixo_core::domain::profile::LaunchProfile {
        let mut profile = self.lockfile.active_profile_cfg();
        match self.f1_settings.get("DARNER_MENU_RES") {
            "720" => {
                profile.scaling_mode = fitlixo_core::domain::profile::ScalingMode::Fixed(720);
            }
            "1080" | "1080to1440" => {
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
        profile
    }

    /// Build and write the runtime config artifact (`darner.toml`) into the
    /// Darner home. Called before EVERY runtime spawn: the launcher passes
    /// only its path (`DARNER_CONFIG`), so the file must exist first. The
    /// same lockfile/profile render byte-identical text (the write is atomic).
    pub fn write_runtime_config_now(&self) -> Result<PathBuf, String> {
        let home = resolve_darner_home(&self.lockfile);
        let profile = self.current_launch_profile();
        // The prompt style: the F1 override wins over the lockfile's choice;
        // an empty override keeps the lockfile's (and `None` keeps the
        // runtime's own default).
        let prompts = {
            let override_value = self.f1_settings.get("DARNER_PROMPTS").trim().to_string();
            if override_value.is_empty() {
                let lock_mode = self.lockfile.darner.prompts_mode.trim().to_string();
                if lock_mode.is_empty() || lock_mode == "pending" {
                    None
                } else {
                    Some(lock_mode)
                }
            } else {
                Some(override_value)
            }
        };
        let path = fitlixo_core::services::runtime_config_service::ensure_written(
            &self.lockfile,
            &profile,
            &home,
            prompts,
            &OsCommandExecutor,
        )?;
        Ok(path)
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
        let profile = self.current_launch_profile();
        // The runtime config artifact: written here, before the spawn, and its
        // path is the only config the process receives (patch 0006 reads it).
        let config_path = match self.write_runtime_config_now() {
            Ok(path) => {
                self.push_log(format!("[+] Runtime config written: {}", path.display()));
                path
            }
            Err(e) => {
                self.push_log(format!(
                    "[-] Runtime config write failed: {e} — not launching."
                ));
                return;
            }
        };
        // The deployed runtime must understand the artifact (the sentinel
        // probe); a stale one is refreshed from the bundled artifact.
        let use_local = self.runtime_artifact_source == crate::i18n::ArtifactSourceUi::Local;
        {
            let mut contract_logs = Vec::new();
            let mut log_fn = |line: String| {
                contract_logs.push(line);
            };
            let contract =
                provisioner::ensure_runtime_contract(&self.lockfile, use_local, &mut log_fn);
            for line in contract_logs {
                self.push_log(line);
            }
            if let Err(e) = contract {
                self.push_log(format!("[-] {e}"));
                return;
            }
        }
        let darner_home = resolve_darner_home(&self.lockfile);
        self.push_log(format!(
            "[*] Launching with config artifact: {}",
            config_path.display()
        ));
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
                let (args, envs) =
                    profile.build_darner_args(&pkg_exe, false, Some(darner_home.as_path()));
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
                    // The launch-time decision to skip the preload: an explicit
                    // per-run override (the bridge lets an explicit variable win
                    // over the artifact — this is the sanctioned use).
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
}
