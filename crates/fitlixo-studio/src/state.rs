use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};

use fitlixo_core::adapters::OsCommandExecutor;
use fitlixo_core::domain::bindings::KeyBindings;
use fitlixo_core::domain::f1_settings::{F1Preset, F1Settings};
use fitlixo_core::domain::lockfile::{FitLixoLockfile, RuntimeBackend};
use fitlixo_core::domain::math_accel::{PrepManifest, Robdd};
use fitlixo_core::services::darner_service::{self, DarnerSdkStatus};
use fitlixo_core::services::git_service::{self, RepoStatus};
use fitlixo_core::services::package_validator::{PackageValidation, validate_package_dir};
use fitlixo_core::services::rig_doctor::{RigDoctorReport, kill_running_runtimes, run_rig_doctor};
use fitlixo_core::services::saves_manager::{backup_saves, latest_log_file, summarize_frame_times};
use fitlixo_core::services::updater_service::{self, UpdateCheckResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSection {
    Dashboard,
    Onboarding,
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
    DarnerDir,
    XMemDir,
    SourceDir,
    DataDir,
}

pub enum BgEvent {
    Log(String),
    FolderPicked(FolderTarget, PathBuf),
    RigDoctor(RigDoctorReport),
    SourceRepoStatus(RepoStatus),
    DarnerVersion(String),
    StudioUpdate(Result<UpdateCheckResult, String>),
    TaskFinished(String),
}

pub struct AppState {
    pub active_tab: NavSection,
    pub config_subtab: ConfigSubTab,
    pub lockfile: FitLixoLockfile,
    pub f1_settings: F1Settings,
    pub key_bindings: KeyBindings,
    pub lock_path: PathBuf,
    pub rig: RigDoctorReport,
    pub pkg_validation: Option<PackageValidation>,
    pub darner_sdk: DarnerSdkStatus,
    pub source_repo: RepoStatus,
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
        let lockfile = FitLixoLockfile::load_or_default(&lock_path);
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
        let source_repo = git_service::inspect_repo(&exec, &lockfile.source_layer.source_dir);
        let boot_certified = Self::check_boot_cert(&lockfile);
        let (tx, rx) = mpsc::channel();

        let active_tab = if lockfile.package_dir.is_none() {
            NavSection::Onboarding
        } else {
            NavSection::Dashboard
        };

        Self {
            active_tab,
            config_subtab: ConfigSubTab::Picture,
            lockfile,
            f1_settings,
            key_bindings,
            lock_path: lock_path.clone(),
            rig,
            pkg_validation,
            darner_sdk,
            source_repo,
            boot_certified,
            studio_update: None,
            logs: vec![
                format!(
                    "FitLixo Studio v{} ready (Clean-Room Synthwave Edition).",
                    env!("CARGO_PKG_VERSION")
                ),
                format!("Lockfile: {}", lock_path.display()),
            ],
            console_open: true,
            busy: false,
            rx,
            tx,
        }
    }

    pub fn profile_robdd_hash(lock: &FitLixoLockfile) -> u64 {
        let p = lock.active_profile_cfg();
        let mut bdd = Robdd::new();
        let mut root = bdd.var(if p.series_x { 1 } else { 0 });
        if p.fullscreen {
            let v = bdd.var(2);
            root = bdd.and(root, v);
        }
        bdd.canonical_hash(root)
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

    pub fn cycle_f1_setting(&mut self, key: &str, options: &[&str]) {
        let cur = self.f1_settings.get(key);
        let idx = options.iter().position(|&o| o == cur).unwrap_or(0);
        let next = options[(idx + 1) % options.len()];
        self.f1_settings.set(key, next);
        self.save_f1_settings();
    }

    pub fn reset_f1_settings(&mut self) {
        self.f1_settings = F1Settings::default();
        self.save_f1_settings();
        self.push_log("[+] Reset all F1 settings to defaults.");
    }

    pub fn push_log(&mut self, line: impl Into<String>) {
        self.logs.push(line.into());
        if self.logs.len() > 250 {
            let drain = self.logs.len() - 250;
            self.logs.drain(0..drain);
        }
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
                            self.lockfile.package_dir = Some(val.dir.clone());
                            if let Some(exe) = &val.exe_name {
                                self.lockfile.package_exe_name = exe.clone();
                            }
                            if val.is_valid {
                                self.push_log(format!(
                                    "[+] Valid GDK package: {} ({} DLLs)",
                                    val.dir.display(),
                                    val.dll_count
                                ));
                            } else {
                                self.push_log(format!(
                                    "[!] Incomplete package at {}",
                                    val.dir.display()
                                ));
                            }
                        }
                        FolderTarget::DarnerDir => {
                            self.lockfile.darner.darner_dir = path.clone();
                            self.lockfile.darner.darner_exe_path = Some(path.join("darner.exe"));
                            self.push_log(format!("[+] Darner dir set: {}", path.display()));
                        }
                        FolderTarget::XMemDir => {
                            self.lockfile.xmem.xmem_dir = path.clone();
                            self.push_log(format!("[+] XMem dir set: {}", path.display()));
                        }
                        FolderTarget::SourceDir => {
                            self.lockfile.source_layer.source_dir = path.clone();
                            self.push_log(format!("[+] SourceLayer dir set: {}", path.display()));
                        }
                        FolderTarget::DataDir => {
                            self.lockfile.data_dir = path.clone();
                            self.push_log(format!("[+] Data dir set: {}", path.display()));
                        }
                    }
                    self.save_lock();
                }
                BgEvent::RigDoctor(report) => {
                    self.rig = report;
                    self.busy = false;
                    self.push_log("[+] Rig Doctor & CUDA UVA diagnostics refreshed.");
                }
                BgEvent::SourceRepoStatus(status) => {
                    self.source_repo = status;
                    self.busy = false;
                }
                BgEvent::DarnerVersion(tag) => {
                    self.lockfile.darner.release_tag = tag.clone();
                    self.save_lock();
                    self.busy = false;
                    self.push_log(format!("[+] Darner release {tag} ready."));
                }
                BgEvent::StudioUpdate(res) => {
                    self.studio_update = Some(res);
                    self.busy = false;
                }
                BgEvent::TaskFinished(msg) => {
                    self.busy = false;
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

    pub fn launch_runtime(&mut self, dry_run: bool) {
        let Some(pkg_dir) = self.lockfile.package_dir.clone() else {
            self.push_log("[-] Set the package folder first in Onboarding.");
            return;
        };
        if self.lockfile.package_exe_name.is_empty() {
            self.push_log("[-] No executable detected in package folder.");
            return;
        }
        let pkg_exe = pkg_dir.join(&self.lockfile.package_exe_name);
        let profile = self.lockfile.active_profile_cfg();
        let skip_precompile = self.boot_certified && !dry_run;
        let runtime = self.lockfile.active_runtime;
        let darner_cfg = self.lockfile.darner.clone();
        let src_cfg = self.lockfile.source_layer.clone();
        let tx = self.tx.clone();

        self.busy = true;
        std::thread::spawn(move || match runtime {
            RuntimeBackend::Darner => {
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
                    "[*] Darner: {} {}",
                    exe.display(),
                    args.join(" ")
                )));
                if dry_run {
                    let _ = tx.send(BgEvent::TaskFinished(
                        "[+] Darner dry-run complete.".to_string(),
                    ));
                    return;
                }
                let mut cmd = Command::new(&exe);
                cmd.args(&args);
                for (k, v) in envs {
                    cmd.env(k, v);
                }
                match cmd.output() {
                    Ok(o) => {
                        let _ = tx.send(BgEvent::TaskFinished(format!(
                            "[+] Darner exited with code {}",
                            o.status.code().unwrap_or(-1)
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
                    "[*] XMem targets Linux/Proton (./run.sh play).".to_string(),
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
                self.push_log("[+] O(1) Smart Boot Lock certified!");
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
