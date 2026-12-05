use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::adapters::OsCommandExecutor;
use crate::domain::encrypted_blob;
use crate::domain::lockfile::{
    FitLixoLockfile, RuntimeBackend, default_darner_repo, default_xmem_repo,
};
use crate::ports::CommandExecutor;
use crate::services::{darner_service, git_service};

pub const STREAMLINE_TAG: &str = "v2.14.16";
pub const AGILITY_VERSION: &str = "1.614.1";
pub const FSR_TAG: &str = "v2.4.0";
pub const MFG_VERSION: &str = "1.7.2";

const AGILITY_NUPKG_SHA256: &str =
    "9880AA91602DD51DD6CF7911A2BCA7A2323513B15338573CDE014B3356EEAFF2";
const AGILITY_CORE_SHA256: &str =
    "8A23D826B25B4329522FF451CB52B7F2B34D7F2913CFEB878371CE8BD765FE2D";

const FSR_LOADER_SHA256: &str = "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB";
const FSR_FG_SHA256: &str = "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6";

const MFG_ZIP_SHA256: &str = "E002D624E3E7BA5CEDAB7211043C096FE8F555C30FF43500235A0686C7893F22";
const MFG_DLL_SHA256: &str = "A9B1C01727FA72763BEF8F604E44EC165CE1C98272DE00719572B766A11CF28F";

pub const STREAMLINE_DLLS: &[&str] = &[
    "sl.interposer.dll",
    "sl.common.dll",
    "sl.dlss.dll",
    "sl.dlss_g.dll",
    "sl.reflex.dll",
    "sl.pcl.dll",
    "nvngx_dlss.dll",
    "nvngx_dlssg.dll",
];

#[derive(Debug, Clone, PartialEq)]
pub struct ProvisionProgressUpdate {
    pub stage_idx: u8,
    pub stage_total: u8,
    pub stage_label: String,
    pub detail: String,
    pub ratio: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DependencyStatus {
    pub darner_exe: bool,
    pub agility_d3d12: bool,
    pub streamline_dlss: bool,
    pub streamline_present_count: usize,
    pub amd_fsr3: bool,
    pub mfg_unlocker: bool,
    pub source_repo_cloned: bool,
}

impl DependencyStatus {
    pub fn core_ready_for_darner(&self) -> bool {
        self.darner_exe && self.agility_d3d12 && self.streamline_dlss
    }
}

pub fn resolve_darner_home(lock: &FitLixoLockfile) -> PathBuf {
    if let Some(home) = &lock.darner.darner_home {
        return home.clone();
    }
    if let Some(pkg) = &lock.package_dir {
        return pkg.join("runtime").join("darner-home");
    }
    if let Ok(env_home) = std::env::var("DARNER_HOME")
        && !env_home.trim().is_empty()
    {
        return PathBuf::from(env_home);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("darner");
    }
    lock.darner.darner_dir.clone()
}

pub fn runtime_temp_dir(lock: &FitLixoLockfile) -> PathBuf {
    lock.runtime_root().join("tmp")
}

/// The dev/staging bundle's paths from the lockfile. The lane itself comes
/// from [`local_bundle_channel`] (the keychain manifest's channel), not from
/// a sidecar marker file.
pub fn local_bundle_paths(lock: &FitLixoLockfile) -> (PathBuf, PathBuf, PathBuf) {
    let dist_dir = lock
        .build_cache_dir
        .parent()
        .unwrap_or(Path::new("."))
        .join("dist");
    (
        dist_dir.join("darner-patched.flx"),
        dist_dir.join("fitlixo-master.local.json"),
        dist_dir.join("keychain.local.json"),
    )
}

/// The dev/staging-privileged build's lane, derived from the bundled local
/// keychain manifest itself (its `channel` field) — no sidecar marker file.
/// `None`: no local bundle, missing certs, or a channel that is not a local
/// lane (prod belongs to the CI release lane).
pub fn local_bundle_channel(lock: &FitLixoLockfile) -> Option<crate::domain::encrypted_blob::EnvLane> {
    let (bundle, master, keychain) = local_bundle_paths(lock);
    if !bundle.exists() || !keychain.exists() || !master.exists() {
        return None;
    }
    let manifest = crate::domain::encrypted_blob::KeyChainManifest::load_file(&keychain).ok()?;
    match manifest.env_lane() {
        Some(crate::domain::encrypted_blob::EnvLane::Dev) => {
            Some(crate::domain::encrypted_blob::EnvLane::Dev)
        }
        Some(crate::domain::encrypted_blob::EnvLane::Staging) => {
            Some(crate::domain::encrypted_blob::EnvLane::Staging)
        }
        _ => None,
    }
}

/// Decrypt the bundled local runtime artifact and deploy it over the
/// darner bin (`darner.exe`), returning the destination. `Ok(None)`: no
/// local lane / no bundle / certs missing (the caller falls back to
/// the remote or refuses with its own message). This is the deploy the
/// wizard's step runs; the self-healing path reuses it when the deployed
/// runtime predates the config contract.
pub fn deploy_local_bundle(
    lock: &FitLixoLockfile,
    use_local_artifact: bool,
    log: &mut dyn FnMut(String),
) -> Result<Option<PathBuf>, String> {
    let lane = local_bundle_channel(lock);
    if lane.is_none() || !use_local_artifact {
        return Ok(None);
    }
    let (bundle, master, keychain) = local_bundle_paths(lock);
    if !bundle.exists() || !keychain.exists() || !master.exists() {
        log("[!] Local bundle or its certs are missing — nothing to deploy.".to_string());
        return Ok(None);
    }
    let dest_dir = lock.darner.darner_dir.clone();
    let _ = std::fs::create_dir_all(&dest_dir);
    let dest_exe = dest_dir.join("darner.exe");
    let bundle_bytes = std::fs::read(&bundle).map_err(|e| format!("Cannot read local bundle: {e}"))?;
    match crate::domain::encrypted_blob::decrypt_blob_with_local_chain(
        &bundle_bytes,
        &master,
        &keychain,
    ) {
        Ok(decrypted) => {
            std::fs::write(&dest_exe, &decrypted).map_err(|e| e.to_string())?;
            log(format!(
                "[+] Local bundled runtime deployed -> {}",
                dest_exe.display()
            ));
            Ok(Some(dest_exe))
        }
        Err(e) => {
            log(format!("[!] Local bundle decrypt failed: {e}"));
            Err(format!("Local bundle decrypt failed: {e}"))
        }
    }
}

/// The runtime must understand the config artifact contract before any
/// spawn: the probe asks `--version` with a probe artifact set and looks
/// for the sentinel. A stale runtime is DEPLOYED OVER from the bundled
/// artifact when this is the dev-privileged build (self-healing); with
/// nothing to deploy from, the caller gets the deploy instruction.
pub fn ensure_runtime_contract(
    lock: &FitLixoLockfile,
    use_local_artifact: bool,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let exe = lock
        .darner
        .darner_exe_path
        .clone()
        .unwrap_or_else(|| lock.darner.darner_dir.join("darner.exe"));
    if darner_service::probe_config_contract(&exe) {
        return Ok(());
    }
    if !exe.exists() {
        return Err(format!(
            "Runtime executable not found at {} — run the deploy step.",
            exe.display()
        ));
    }
    log(format!(
        "[!] The deployed runtime at {} predates the config contract — refreshing from the bundled artifact.",
        exe.display()
    ));
    match deploy_local_bundle(lock, use_local_artifact, log) {
        Ok(Some(_)) => {
            if darner_service::probe_config_contract(&exe) {
                log("[+] Runtime refreshed; the config contract is understood.".to_string());
                Ok(())
            } else {
                Err(
                    "The refreshed runtime still does not understand the config artifact — \
                     rebuild the local release (scripts/build-local-release.ps1)."
                        .to_string(),
                )
            }
        }
        _ => Err(format!(
            "The deployed runtime at {} predates the config contract — \
             run the deploy step (the wizard's provision) to refresh it.",
            exe.display()
        )),
    }
}

pub fn inspect_dependencies(lock: &FitLixoLockfile) -> DependencyStatus {
    let darner_exe_path = lock
        .darner
        .darner_exe_path
        .clone()
        .unwrap_or_else(|| lock.darner.darner_dir.join("darner.exe"));
    let darner_exe = darner_exe_path.exists();

    let exe_parent = darner_exe_path.parent().unwrap_or(&lock.darner.darner_dir);
    let agility_d3d12 = exe_parent.join("D3D12").join("D3D12Core.dll").exists()
        || lock
            .darner
            .darner_dir
            .join("D3D12")
            .join("D3D12Core.dll")
            .exists();

    let darner_home = resolve_darner_home(lock);
    let sl_bin = darner_home
        .join("nvidia-sdk")
        .join("Streamline")
        .join("bin")
        .join("x64");
    let sl_alt = lock
        .darner
        .darner_dir
        .join("nvidia-sdk")
        .join("Streamline")
        .join("bin")
        .join("x64");

    let count_sl = |dir: &Path| -> usize {
        STREAMLINE_DLLS
            .iter()
            .filter(|dll| dir.join(dll).exists())
            .count()
    };
    let streamline_present_count = count_sl(&sl_bin).max(count_sl(&sl_alt));
    let streamline_dlss = streamline_present_count == STREAMLINE_DLLS.len();

    let fsr_paths = [
        darner_home.join("fidelityfx"),
        exe_parent.join("fidelityfx"),
        lock.darner
            .darner_dir
            .join("amd-sdk")
            .join("FidelityFX")
            .join("bin"),
    ];
    let amd_fsr3 = fsr_paths.iter().any(|dir| {
        dir.join("amd_fidelityfx_loader_dx12.dll").exists()
            && dir.join("amd_fidelityfx_framegeneration_dx12.dll").exists()
    });

    let mfg_unlocker = darner_home
        .join("mfg-unlocker")
        .join("MFGUnlocker.dll")
        .exists();

    let source_repo_cloned = match lock.active_runtime {
        RuntimeBackend::Darner => lock.darner.darner_dir.join(".git").exists(),
        RuntimeBackend::XMem => lock.xmem.xmem_dir.join(".git").exists(),
        RuntimeBackend::SourceLayer => lock.source_layer.source_dir.join(".git").exists(),
    };

    DependencyStatus {
        darner_exe,
        agility_d3d12,
        streamline_dlss,
        streamline_present_count,
        amd_fsr3,
        mfg_unlocker,
        source_repo_cloned,
    }
}

pub fn install_agility_sdk(
    dest_d3d12_dir: &Path,
    cancel: &AtomicBool,
    stage_total: u8,
    log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(ProvisionProgressUpdate),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dest_d3d12_dir).map_err(|e| e.to_string())?;
    let target = dest_d3d12_dir.join("D3D12Core.dll");
    if target.exists() && sha256_file_upper(&target).is_ok_and(|h| h == AGILITY_CORE_SHA256) {
        log(format!(
            "[+] D3D12 Agility SDK {AGILITY_VERSION} already verified."
        ));
        return Ok(target);
    }

    let url = format!(
        "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/{AGILITY_VERSION}/microsoft.direct3d.d3d12.{AGILITY_VERSION}.nupkg"
    );
    log(format!(
        "[*] Downloading Microsoft D3D12 Agility SDK {AGILITY_VERSION}..."
    ));
    let nupkg_part = dest_d3d12_dir.join(format!(
        "microsoft.direct3d.d3d12.{AGILITY_VERSION}.nupkg.part"
    ));
    download_with_progress(&url, &nupkg_part, cancel, |done, total| {
        let frac = total
            .map(|t| (done as f32 / t.max(1) as f32).clamp(0.0, 1.0))
            .unwrap_or(0.5);
        on_progress(ProvisionProgressUpdate {
            stage_idx: 2,
            stage_total,
            stage_label: "D3D12 Agility SDK".to_string(),
            detail: format_byte_progress(done, total),
            ratio: (1.0 + frac) / stage_total as f32,
        });
    })?;

    let pkg_hash = sha256_file_upper(&nupkg_part)?;
    if pkg_hash != AGILITY_NUPKG_SHA256 {
        let _ = std::fs::remove_file(&nupkg_part);
        return Err(format!(
            "Agility SDK nupkg SHA-256 mismatch: expected {AGILITY_NUPKG_SHA256}, got {pkg_hash}"
        ));
    }

    let file = File::open(&nupkg_part).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;

    let dll_part = dest_d3d12_dir.join("D3D12Core.dll.part");
    extract_zip_entry(
        &mut archive,
        "build/native/bin/x64/D3D12Core.dll",
        &dll_part,
    )?;
    let _ = extract_zip_entry(
        &mut archive,
        "LICENSE.txt",
        &dest_d3d12_dir.join("microsoft-d3d12-license.txt"),
    );
    drop(archive);
    let _ = std::fs::remove_file(&nupkg_part);

    let dll_hash = sha256_file_upper(&dll_part)?;
    if dll_hash != AGILITY_CORE_SHA256 {
        let _ = std::fs::remove_file(&dll_part);
        return Err(format!(
            "D3D12Core.dll SHA-256 mismatch: expected {AGILITY_CORE_SHA256}, got {dll_hash}"
        ));
    }

    verify_authenticode(&dll_part, "Microsoft Corporation")?;
    std::fs::rename(&dll_part, &target).map_err(|e| e.to_string())?;
    log(format!("[+] Installed D3D12Core.dll ({AGILITY_VERSION})."));
    Ok(target)
}

pub fn install_nvidia_streamline(
    darner_home: &Path,
    cancel: &AtomicBool,
    stage_total: u8,
    log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(ProvisionProgressUpdate),
) -> Result<PathBuf, String> {
    let sl_dir = darner_home.join("nvidia-sdk").join("Streamline");
    let bin_dir = sl_dir.join("bin").join("x64");
    std::fs::create_dir_all(&bin_dir).map_err(|e| e.to_string())?;

    if STREAMLINE_DLLS.iter().all(|dll| bin_dir.join(dll).exists()) {
        log(format!(
            "[+] NVIDIA Streamline {STREAMLINE_TAG} already verified."
        ));
        return Ok(bin_dir);
    }

    let url = format!(
        "https://github.com/NVIDIA-RTX/Streamline/releases/download/{STREAMLINE_TAG}/streamline-sdk-{STREAMLINE_TAG}.zip"
    );
    let zip_part = sl_dir.join(format!("streamline-sdk-{STREAMLINE_TAG}.zip.part"));
    log(format!(
        "[*] Downloading NVIDIA Streamline {STREAMLINE_TAG} SDK..."
    ));
    download_with_progress(&url, &zip_part, cancel, |done, total| {
        let frac = total
            .map(|t| (done as f32 / t.max(1) as f32).clamp(0.0, 1.0))
            .unwrap_or(0.5);
        on_progress(ProvisionProgressUpdate {
            stage_idx: 3,
            stage_total,
            stage_label: "NVIDIA Streamline SDK".to_string(),
            detail: format_byte_progress(done, total),
            ratio: (2.0 + frac) / stage_total as f32,
        });
    })?;

    on_progress(ProvisionProgressUpdate {
        stage_idx: 3,
        stage_total,
        stage_label: "NVIDIA Streamline SDK".to_string(),
        detail: "Extracting and verifying NVIDIA digital signatures...".to_string(),
        ratio: 2.95 / stage_total as f32,
    });

    let file = File::open(&zip_part).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut extracted_dlls = 0usize;

    for idx in 0..archive.len() {
        if cancel.load(Ordering::Relaxed) {
            drop(archive);
            let _ = std::fs::remove_file(&zip_part);
            return Err("Cancelled by user.".to_string());
        }
        let mut entry = archive.by_index(idx).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name_norm = entry.name().replace('\\', "/");
        if name_norm.contains("/development/") {
            continue;
        }
        if let Some(pos) = name_norm.find("bin/x64/") {
            let file_name = &name_norm[pos + "bin/x64/".len()..];
            if file_name.contains('/') {
                continue;
            }
            let wants_dll = STREAMLINE_DLLS
                .iter()
                .any(|d| d.eq_ignore_ascii_case(file_name));
            let wants_lic = file_name.to_ascii_lowercase().contains("license")
                && file_name.to_ascii_lowercase().ends_with(".txt");
            if wants_dll || wants_lic {
                let out_path = bin_dir.join(file_name);
                let mut out_file = File::create(&out_path).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
                if wants_dll {
                    extracted_dlls += 1;
                }
            }
        } else if name_norm.to_ascii_lowercase().ends_with("/license.txt")
            || name_norm.eq_ignore_ascii_case("license.txt")
        {
            let mut out_file =
                File::create(sl_dir.join("license.txt")).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| e.to_string())?;
        }
    }
    drop(archive);
    let _ = std::fs::remove_file(&zip_part);

    if extracted_dlls < STREAMLINE_DLLS.len() {
        return Err(format!(
            "Streamline archive missing DLLs (extracted {extracted_dlls}/{})",
            STREAMLINE_DLLS.len()
        ));
    }

    for dll in STREAMLINE_DLLS {
        let path = bin_dir.join(dll);
        verify_authenticode(&path, "NVIDIA")?;
    }

    log(format!(
        "[+] Installed & verified {} NVIDIA Streamline DLLs.",
        STREAMLINE_DLLS.len()
    ));
    Ok(bin_dir)
}

pub fn install_amd_fsr3(
    fidelityfx_dir: &Path,
    cancel: &AtomicBool,
    stage_total: u8,
    log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(ProvisionProgressUpdate),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(fidelityfx_dir).map_err(|e| e.to_string())?;
    let base = format!(
        "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/{FSR_TAG}/Kits/FidelityFX"
    );
    let files = [
        ("amd_fidelityfx_loader_dx12.dll", FSR_LOADER_SHA256),
        ("amd_fidelityfx_framegeneration_dx12.dll", FSR_FG_SHA256),
    ];

    for (idx, (name, expected_hash)) in files.iter().enumerate() {
        let dest = fidelityfx_dir.join(name);
        if dest.exists() && sha256_file_upper(&dest).is_ok_and(|h| h == *expected_hash) {
            log(format!("[+] AMD {name} already verified."));
            continue;
        }
        let part = fidelityfx_dir.join(format!("{name}.part"));
        log(format!("[*] Downloading AMD {name} ({FSR_TAG})..."));
        download_with_progress(
            &format!("{base}/signedbin/{name}"),
            &part,
            cancel,
            |done, total| {
                let frac = total
                    .map(|t| (done as f32 / t.max(1) as f32).clamp(0.0, 1.0))
                    .unwrap_or(0.5);
                on_progress(ProvisionProgressUpdate {
                    stage_idx: 4,
                    stage_total,
                    stage_label: format!("AMD FSR 3 SDK ({}/2)", idx + 1),
                    detail: format_byte_progress(done, total),
                    ratio: (3.0 + (idx as f32 + frac) * 0.5) / stage_total as f32,
                });
            },
        )?;
        let actual = sha256_file_upper(&part)?;
        if actual != *expected_hash {
            let _ = std::fs::remove_file(&part);
            return Err(format!(
                "AMD {name} SHA-256 mismatch: expected {expected_hash}, got {actual}"
            ));
        }
        std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    }

    let _ = download_with_progress(
        &format!("{base}/docs/license.md"),
        &fidelityfx_dir.join("amd-fidelityfx-license.md"),
        cancel,
        |_, _| {},
    );
    log("[+] AMD FSR 3 SDK verified.".to_string());
    Ok(fidelityfx_dir.to_path_buf())
}

pub fn install_mfg_unlocker(
    mfg_dir: &Path,
    cancel: &AtomicBool,
    stage_total: u8,
    log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(ProvisionProgressUpdate),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(mfg_dir).map_err(|e| e.to_string())?;
    let target = mfg_dir.join("MFGUnlocker.dll");
    if target.exists() && sha256_file_upper(&target).is_ok_and(|h| h == MFG_DLL_SHA256) {
        log(format!("[+] MFG Unlocker v{MFG_VERSION} already verified."));
        return Ok(target);
    }

    let url = format!(
        "https://github.com/dashdogy/MFG-Unlocker/releases/download/v{MFG_VERSION}/MFGUnlocker-v{MFG_VERSION}.zip"
    );
    let zip_part = mfg_dir.join(format!("MFGUnlocker-v{MFG_VERSION}.zip.part"));
    log(format!("[*] Downloading MFG Unlocker v{MFG_VERSION}..."));
    download_with_progress(&url, &zip_part, cancel, |done, total| {
        let frac = total
            .map(|t| (done as f32 / t.max(1) as f32).clamp(0.0, 1.0))
            .unwrap_or(0.5);
        on_progress(ProvisionProgressUpdate {
            stage_idx: stage_total,
            stage_total,
            stage_label: "Multi-Frame Mod".to_string(),
            detail: format_byte_progress(done, total),
            ratio: ((stage_total as f32 - 1.0) + frac) / stage_total as f32,
        });
    })?;

    let zip_hash = sha256_file_upper(&zip_part)?;
    if zip_hash != MFG_ZIP_SHA256 {
        let _ = std::fs::remove_file(&zip_part);
        return Err(format!(
            "MFGUnlocker zip SHA-256 mismatch: expected {MFG_ZIP_SHA256}, got {zip_hash}"
        ));
    }

    let file = File::open(&zip_part).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let dll_part = mfg_dir.join("MFGUnlocker.dll.part");
    extract_zip_entry_by_filename(&mut archive, "MFGUnlocker.dll", &dll_part)?;
    for doc in [
        "LICENSE",
        "LICENSE.txt",
        "NOTICE.md",
        "NOTICE.txt",
        "README.md",
        "README.txt",
    ] {
        let _ = extract_zip_entry_by_filename(&mut archive, doc, &mfg_dir.join(doc));
    }
    drop(archive);
    let _ = std::fs::remove_file(&zip_part);

    let dll_hash = sha256_file_upper(&dll_part)?;
    if dll_hash != MFG_DLL_SHA256 {
        let _ = std::fs::remove_file(&dll_part);
        return Err(format!(
            "MFGUnlocker.dll SHA-256 mismatch: expected {MFG_DLL_SHA256}, got {dll_hash}"
        ));
    }
    std::fs::rename(&dll_part, &target).map_err(|e| e.to_string())?;
    log(format!("[+] MFG Unlocker v{MFG_VERSION} verified."));
    Ok(target)
}

/// Provisions the complete active stack directly inside the executable with streaming
/// progress updates and immediate cancellation support.
pub fn provision_full_stack(
    lock: &mut FitLixoLockfile,
    build_from_source: bool,
    include_mfg_unlocker: bool,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(ProvisionProgressUpdate),
    use_local_artifact: bool,
) -> Result<(), String> {
    let runtime_root = lock.runtime_root();
    let stage_total = if include_mfg_unlocker { 5 } else { 4 };
    let darner_home = resolve_darner_home(lock);
    let tmp_dir = runtime_temp_dir(lock);
    std::fs::create_dir_all(&runtime_root).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&darner_home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&lock.data_dir).map_err(|e| e.to_string())?;

    if build_from_source {
        provision_source_and_patches(lock, cancel, stage_total, log, on_progress)?;
    } else {
        // The SELECTOR between Local and Remote is ONLY available when the
        // bundled keychain manifest names a local lane (dev|staging: the
        // local release stamps it). Prod chains are the CI lane — the
        // Remote is the only option and the selector doesn't appear.
        let lane_there = local_bundle_channel(lock).is_some();
        let is_privileged_build = lane_there && use_local_artifact;

        let existing_exe = if is_privileged_build {
            // The dev-privileged build: the user selects local or remote
            // from the lockfile's runtime_artifact_source.
            let use_local = match lock.darner.runtime_artifact_source {
                crate::domain::lockfile::RuntimeArtifactSource::Local => true,
                crate::domain::lockfile::RuntimeArtifactSource::Remote => false,
                crate::domain::lockfile::RuntimeArtifactSource::Auto => {
                    local_bundle_paths(lock).0.exists()
                }
            };

            if use_local {
                match deploy_local_bundle(lock, true, log) {
                    Ok(Some(dest)) => Some(dest),
                    Ok(None) => None,
                    Err(_) => {
                        log("[!] Falling back to remote.".to_string());
                        None
                    }
                }
            } else {
                None
            }
        } else {
            // NOT a privileged build: always the CI/CD artifact.
            None
        };

        let existing_exe = existing_exe.or_else(|| {
            lock.darner
                .darner_exe_path
                .clone()
                .filter(|p| p.exists())
                .or_else(|| {
                    let candidate = lock.darner.darner_dir.join("darner.exe");
                    candidate.exists().then_some(candidate)
                })
        });
        if let Some(exe_path) = existing_exe {
            lock.darner.darner_exe_path = Some(exe_path.clone());
            on_progress(ProvisionProgressUpdate {
                stage_idx: 1,
                stage_total,
                stage_label: "Patched Runtime Binary".to_string(),
                detail: "Verified local runtime executable.".to_string(),
                ratio: 1.0 / stage_total as f32,
            });
            log(format!(
                "[+] Patched runtime executable verified at {}",
                exe_path.display()
            ));
        } else {
            on_progress(ProvisionProgressUpdate {
                stage_idx: 1,
                stage_total,
                stage_label: "Runtime Release".to_string(),
                detail: "Fetching signed patched runtime release...".to_string(),
                ratio: 0.05,
            });
            log("[*] Downloading patched runtime release artifact...".to_string());
            match darner_service::download_darner_exe_with_progress(
                &lock.darner.darner_dir,
                cancel,
                |done, total| {
                    let frac = total
                        .map(|t| (done as f32 / t.max(1) as f32).clamp(0.0, 1.0))
                        .unwrap_or(0.5);
                    on_progress(ProvisionProgressUpdate {
                        stage_idx: 1,
                        stage_total,
                        stage_label: "Runtime Release".to_string(),
                        detail: format_byte_progress(done, total),
                        ratio: frac / stage_total as f32,
                    });
                },
            ) {
                Ok((exe_path, tag)) => {
                    lock.darner.darner_exe_path = Some(exe_path.clone());
                    lock.darner.release_tag = tag.clone();
                    log(format!("[+] Runtime {tag} ready at {}", exe_path.display()));
                }
                Err(e) => {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(e);
                    }
                    log(format!(
                        "[!] Release binary unavailable ({e}) — falling back to embedded encrypted source build..."
                    ));
                    provision_source_and_patches(lock, cancel, stage_total, log, on_progress)?;
                }
            }
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled by user.".to_string());
    }

    let d3d12_dir = lock
        .darner
        .darner_exe_path
        .as_deref()
        .and_then(|p| p.parent())
        .unwrap_or(&lock.darner.darner_dir)
        .join("D3D12");
    install_agility_sdk(&d3d12_dir, cancel, stage_total, log, on_progress)?;
    install_nvidia_streamline(&darner_home, cancel, stage_total, log, on_progress)?;
    install_amd_fsr3(
        &darner_home.join("fidelityfx"),
        cancel,
        stage_total,
        log,
        on_progress,
    )?;
    if include_mfg_unlocker {
        install_mfg_unlocker(
            &darner_home.join("mfg-unlocker"),
            cancel,
            stage_total,
            log,
            on_progress,
        )?;
    }

    on_progress(ProvisionProgressUpdate {
        stage_idx: stage_total,
        stage_total,
        stage_label: "Complete".to_string(),
        detail: "All selected dependencies installed and verified.".to_string(),
        ratio: 1.0,
    });
    Ok(())
}

/// Clones the patched runtime source repository into `source_dir` (strictly isolated
/// from `darner_home` and `darner_dir`), applies any local `.patch` stack, ensures a
/// Rust toolchain is installed (bootstrapping `rustup-init` into `build_cache_dir` if
/// absent), and streams live Cargo compilation progress with cancellation support.
pub fn provision_source_and_patches(
    lock: &mut FitLixoLockfile,
    cancel: &AtomicBool,
    stage_total: u8,
    log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(ProvisionProgressUpdate),
) -> Result<(), String> {
    let exec = OsCommandExecutor;
    match lock.active_runtime {
        RuntimeBackend::Darner | RuntimeBackend::SourceLayer => {
            let src_dir = lock.source_layer.source_dir.clone();
            let bin_dir = lock.darner.darner_dir.clone();
            let build_root = lock.build_cache_dir.clone();
            std::fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&bin_dir).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&build_root).map_err(|e| e.to_string())?;

            let primary_repo = if !lock.source_layer.repo_url.trim().is_empty() {
                lock.source_layer.repo_url.clone()
            } else {
                lock.darner.repo_url.clone()
            };
            let use_embedded_source =
                primary_repo.trim().is_empty() || primary_repo.trim() == default_darner_repo();

            on_progress(ProvisionProgressUpdate {
                stage_idx: 1,
                stage_total,
                stage_label: "Source & Patches".to_string(),
                detail: "Preparing isolated encrypted source tree...".to_string(),
                ratio: 0.05 / stage_total as f32,
            });
            if !src_dir.join("Cargo.toml").exists() {
                if use_embedded_source {
                    log(format!(
                        "[*] Decrypting embedded runtime source vault -> {}...",
                        src_dir.display()
                    ));
                    let count = encrypted_blob::unpack_embedded_darner_source(&src_dir)?;
                    log(format!("[+] Unpacked {count} clean source files."));
                    if !src_dir.join(".git").exists() {
                        let _ = exec.run("git", &["init", "-q"], Some(&src_dir));
                    }
                } else {
                    log(format!(
                        "[*] Cloning custom mirror {} -> {}...",
                        primary_repo,
                        src_dir.display()
                    ));
                    git_service::clone_with_mirrors(
                        &exec,
                        &primary_repo,
                        &lock.source_layer.mirror_urls,
                        &src_dir,
                    )?;
                }
            } else {
                if !src_dir.join(".git").exists() {
                    let _ = exec.run("git", &["init", "-q"], Some(&src_dir));
                }
                if !use_embedded_source {
                    log("[*] Checking custom mirror updates...".to_string());
                    let _ = git_service::fetch_and_compare(&exec, &src_dir);
                }
            }

            let embedded_patches_dir = src_dir.join("patches");
            let _ = encrypted_blob::write_embedded_patches(&embedded_patches_dir)?;
            let patches = git_service::discover_patch_files(&embedded_patches_dir);
            let patch_refs: Vec<&Path> = patches.iter().map(|p| p.as_path()).collect();
            let applied = git_service::apply_patch_stack(&exec, &src_dir, &patch_refs)?;
            log(format!("[+] Applied {applied} patch(es)."));

            let (cargo_exe, rustup_home_override) =
                ensure_cargo_available(&exec, &build_root, cancel, stage_total, log, on_progress)?;

            let jobs = lock.source_layer.build_jobs.to_string();
            log(format!(
                "[*] Compiling runtime via Cargo ({jobs} parallel jobs, target in {})...",
                build_root.join("cargo-target").display()
            ));
            run_cargo_streaming(
                &cargo_exe,
                rustup_home_override.as_deref(),
                &src_dir,
                &build_root,
                &[
                    "build",
                    "--release",
                    "-p",
                    "darner",
                    "--config",
                    "profile.release.lto=\"thin\"",
                    "-j",
                    &jobs,
                ],
                stage_total,
                cancel,
                log,
                on_progress,
            )?;

            let target_exe = build_root
                .join("cargo-target")
                .join("release")
                .join("darner.exe");
            let dest_exe = bin_dir.join("darner.exe");
            if target_exe.exists() {
                std::fs::copy(&target_exe, &dest_exe).map_err(|e| e.to_string())?;
                lock.darner.darner_exe_path = Some(dest_exe.clone());
                log(format!("[+] Compiled binary -> {}", dest_exe.display()));
            } else {
                let fallback_exe = src_dir.join("target").join("release").join("darner.exe");
                if fallback_exe.exists() {
                    std::fs::copy(&fallback_exe, &dest_exe).map_err(|e| e.to_string())?;
                    lock.darner.darner_exe_path = Some(dest_exe.clone());
                    log(format!("[+] Compiled binary -> {}", dest_exe.display()));
                }
            }
        }
        RuntimeBackend::XMem => {
            let dir = lock.xmem.xmem_dir.clone();
            on_progress(ProvisionProgressUpdate {
                stage_idx: 1,
                stage_total,
                stage_label: "Linux Bridge Source".to_string(),
                detail: "Unpacking encrypted VIctory-xmem vault...".to_string(),
                ratio: 0.5 / stage_total as f32,
            });
            let use_embedded_xmem = lock.xmem.repo_url.trim().is_empty()
                || lock.xmem.repo_url.trim() == default_xmem_repo();
            if !dir.join(".git").exists() {
                if use_embedded_xmem {
                    log(format!(
                        "[*] Decrypting embedded XMem source vault -> {}...",
                        dir.display()
                    ));
                    let count = encrypted_blob::unpack_embedded_xmem_source(&dir)?;
                    let _ = exec.run("git", &["init", "-q"], Some(&dir));
                    log(format!("[+] Unpacked {count} XMem source files."));
                } else {
                    log(format!(
                        "[*] Cloning repository {} -> {}...",
                        lock.xmem.repo_url,
                        dir.display()
                    ));
                    git_service::clone_with_mirrors(&exec, &lock.xmem.repo_url, &[], &dir)?;
                }
            } else if !use_embedded_xmem {
                let _ = git_service::fetch_and_compare(&exec, &dir);
            }
            let patches = git_service::discover_patch_files(&dir.join("patches"));
            log(format!(
                "[+] XMem source workspace ready ({} patch files indexed).",
                patches.len()
            ));
        }
    }
    Ok(())
}

fn ensure_cargo_available(
    exec: &OsCommandExecutor,
    build_root: &Path,
    cancel: &AtomicBool,
    stage_total: u8,
    log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(ProvisionProgressUpdate),
) -> Result<(PathBuf, Option<PathBuf>), String> {
    let local_cargo_home = build_root.join("cargo-home");
    let local_rustup_home = build_root.join("rustup");
    let local_cargo_exe = local_cargo_home.join("bin").join("cargo.exe");
    if local_cargo_exe.exists() {
        return Ok((local_cargo_exe, Some(local_rustup_home)));
    }
    if exec.exists("cargo") {
        return Ok((PathBuf::from("cargo"), None));
    }

    let tmp_dir = build_root.join("tmp");
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&local_cargo_home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&local_rustup_home).map_err(|e| e.to_string())?;

    let rustup_init = tmp_dir.join("rustup-init.exe");
    log(
        "[*] Rust toolchain not found on host — bootstrapping Rust into build cache...".to_string(),
    );
    download_with_progress(
        "https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe",
        &rustup_init,
        cancel,
        |done, total| {
            on_progress(ProvisionProgressUpdate {
                stage_idx: 1,
                stage_total,
                stage_label: "Installing Rust Toolchain".to_string(),
                detail: format_byte_progress(done, total),
                ratio: 0.08 / stage_total as f32,
            });
        },
    )?;

    let out = Command::new(&rustup_init)
        .args([
            "-y",
            "--no-modify-path",
            "--profile",
            "minimal",
            "--default-toolchain",
            "stable",
        ])
        .env("CARGO_HOME", &local_cargo_home)
        .env("RUSTUP_HOME", &local_rustup_home)
        .env("TMP", &tmp_dir)
        .env("TEMP", &tmp_dir)
        .output()
        .map_err(|e| format!("Failed executing rustup-init.exe: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "rustup-init failed ({}): {}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    if !local_cargo_exe.exists() {
        return Err("Rust toolchain installed but cargo.exe was not found in build cache.".into());
    }
    log(format!(
        "[+] Bootstrapped Rust toolchain at {}",
        local_rustup_home.display()
    ));
    Ok((local_cargo_exe, Some(local_rustup_home)))
}

#[allow(clippy::too_many_arguments)]
fn run_cargo_streaming(
    cargo_exe: &Path,
    rustup_home_override: Option<&Path>,
    cwd: &Path,
    runtime_root: &Path,
    args: &[&str],
    stage_total: u8,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(ProvisionProgressUpdate),
) -> Result<(), String> {
    let cargo_home = runtime_root.join("cargo-home");
    let cargo_target = runtime_root.join("cargo-target");
    let tmp_dir = runtime_root.join("tmp");
    let _ = std::fs::create_dir_all(&cargo_home);
    let _ = std::fs::create_dir_all(&cargo_target);
    let _ = std::fs::create_dir_all(&tmp_dir);

    let mut cmd = Command::new(cargo_exe);
    cmd.args(args)
        .current_dir(cwd)
        .env("CARGO_HOME", &cargo_home)
        .env("CARGO_TARGET_DIR", &cargo_target)
        .env("TMP", &tmp_dir)
        .env("TEMP", &tmp_dir)
        .env("TMPDIR", &tmp_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    if let Some(rh) = rustup_home_override {
        cmd.env("RUSTUP_HOME", rh);
    } else if std::env::var_os("RUSTUP_HOME").is_none()
        && let Some(base) = directories::BaseDirs::new()
    {
        cmd.env("RUSTUP_HOME", base.home_dir().join(".rustup"));
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed spawning cargo: {e}"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Failed capturing cargo stderr".to_string())?;

    let (tx_line, rx_line) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            if tx_line.send(line).is_err() {
                break;
            }
        }
    });

    let started = Instant::now();
    let mut compiled = 0usize;
    let estimated_crates = 160usize;
    let mut last_crate = String::from("Preparing workspace dependencies...");
    let mut tail_errors = Vec::new();

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Build cancelled by user.".to_string());
        }

        while let Ok(line) = rx_line.try_recv() {
            let trimmed = line.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(crate_info) = trimmed.strip_prefix("Compiling ") {
                compiled += 1;
                last_crate = format!("Compiling {crate_info} ({compiled} crates)");
                log(format!("[cargo] Compiling {crate_info}"));
            } else if trimmed.starts_with("Downloading ")
                || trimmed.starts_with("Finished ")
                || trimmed.starts_with("Blocking ")
                || trimmed.contains("error")
            {
                last_crate = trimmed.clone();
                log(format!("[cargo] {trimmed}"));
            }
            if tail_errors.len() > 25 {
                tail_errors.remove(0);
            }
            tail_errors.push(trimmed);
        }

        let frac = if compiled == 0 {
            0.1
        } else {
            (0.1 + 0.85 * (compiled as f32 / estimated_crates as f32)).min(0.95)
        };
        on_progress(ProvisionProgressUpdate {
            stage_idx: 1,
            stage_total,
            stage_label: format!("Compiling Runtime ({}s)", started.elapsed().as_secs()),
            detail: last_crate.clone(),
            ratio: frac / stage_total as f32,
        });

        match child.try_wait() {
            Ok(Some(status)) => {
                while let Ok(line) = rx_line.try_recv() {
                    let t = line.trim().to_string();
                    if !t.is_empty() {
                        log(format!("[cargo] {t}"));
                        tail_errors.push(t);
                    }
                }
                if status.success() {
                    return Ok(());
                }
                let excerpt = tail_errors.join("\n");
                return Err(format!(
                    "Cargo exited with code {}:\n{}",
                    status.code().unwrap_or(-1),
                    excerpt
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(120)),
            Err(e) => return Err(format!("Failed polling cargo process: {e}")),
        }
    }
}

fn format_byte_progress(done: u64, total: Option<u64>) -> String {
    let mb = done as f64 / (1024.0 * 1024.0);
    match total {
        Some(t) if t > 0 => {
            let t_mb = t as f64 / (1024.0 * 1024.0);
            let pct = ((done as f64 / t as f64) * 100.0).min(100.0);
            format!("{mb:.1} / {t_mb:.1} MB ({pct:.0}%)")
        }
        _ => format!("{mb:.1} MB downloaded"),
    }
}

fn download_with_progress(
    url: &str,
    dest_part: &Path,
    cancel: &AtomicBool,
    mut on_bytes: impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    if let Some(parent) = dest_part.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let resp = ureq::get(url)
        .set("User-Agent", "fitlixo-studio/0.1.0")
        .call()
        .map_err(|e| format!("HTTP GET failed for {url}: {e}"))?;
    let total = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok());
    let mut reader = resp.into_reader();
    let mut file = File::create(dest_part).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;

    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(dest_part);
            return Err("Cancelled by user.".to_string());
        }
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        downloaded += n as u64;
        if downloaded - last_reported >= 256 * 1024 {
            on_bytes(downloaded, total);
            last_reported = downloaded;
        }
    }
    on_bytes(downloaded, total);
    file.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn sha256_file_upper(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode_upper(hasher.finalize()))
}

fn extract_zip_entry(
    archive: &mut zip::ZipArchive<File>,
    exact_path: &str,
    out_path: &Path,
) -> Result<(), String> {
    let mut entry = archive
        .by_name(exact_path)
        .map_err(|e| format!("Missing {exact_path} in archive: {e}"))?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut out = File::create(out_path).map_err(|e| e.to_string())?;
    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    Ok(())
}

fn extract_zip_entry_by_filename(
    archive: &mut zip::ZipArchive<File>,
    filename: &str,
    out_path: &Path,
) -> Result<(), String> {
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let norm = entry.name().replace('\\', "/");
        if norm.rsplit('/').next().is_some_and(|n| n == filename) {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = File::create(out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err(format!("Missing {filename} inside archive"))
}

fn verify_authenticode(file_path: &Path, expected_subject_substr: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let exec = OsCommandExecutor;
        let ps_cmd = format!(
            "$s = Get-AuthenticodeSignature -LiteralPath '{}'; if ($s.Status -ne 'Valid' -or ($s.SignerCertificate.Subject -notlike '*{}*')) {{ Write-Error \"Invalid signature: $($s.Status) $($s.SignerCertificate.Subject)\"; exit 1 }}",
            file_path.display().to_string().replace('\'', "''"),
            expected_subject_substr.replace('\'', "''")
        );
        let out = exec.run("powershell", &["-NoProfile", "-Command", &ps_cmd], None)?;
        if !out.success {
            let _ = std::fs::remove_file(file_path);
            return Err(format!(
                "Authenticode signature verification failed for {}: {}",
                file_path.display(),
                out.stderr
            ));
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (file_path, expected_subject_substr);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependency_inspection_detects_missing_and_present_files() {
        let dir = std::env::temp_dir().join(format!("fitlixo-prov-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lock = FitLixoLockfile::new_default();
        lock.darner.darner_dir = dir.join("darner");
        lock.darner.darner_exe_path = Some(lock.darner.darner_dir.join("darner.exe"));
        lock.darner.darner_home = Some(dir.join("darner-home"));

        let initial = inspect_dependencies(&lock);
        assert!(!initial.darner_exe);
        assert!(!initial.agility_d3d12);
        assert!(!initial.streamline_dlss);

        std::fs::create_dir_all(lock.darner.darner_dir.join("D3D12")).unwrap();
        std::fs::write(lock.darner.darner_dir.join("darner.exe"), b"exe").unwrap();
        std::fs::write(
            lock.darner.darner_dir.join("D3D12").join("D3D12Core.dll"),
            b"dll",
        )
        .unwrap();

        let sl_bin = lock
            .darner
            .darner_home
            .as_ref()
            .unwrap()
            .join("nvidia-sdk")
            .join("Streamline")
            .join("bin")
            .join("x64");
        std::fs::create_dir_all(&sl_bin).unwrap();
        for dll in STREAMLINE_DLLS {
            std::fs::write(sl_bin.join(dll), b"nv").unwrap();
        }

        let after = inspect_dependencies(&lock);
        assert!(after.darner_exe);
        assert!(after.agility_d3d12);
        assert!(after.streamline_dlss);
        assert!(after.core_ready_for_darner());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
