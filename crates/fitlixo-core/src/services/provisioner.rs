use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::adapters::OsCommandExecutor;
use crate::domain::lockfile::{FitLixoLockfile, RuntimeBackend};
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

#[derive(Debug, Clone, PartialEq, Eq)]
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
    let c1 = count_sl(&sl_bin);
    let c2 = count_sl(&sl_alt);
    let streamline_present_count = c1.max(c2);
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
    log: &mut dyn FnMut(String),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dest_d3d12_dir).map_err(|e| e.to_string())?;
    let target = dest_d3d12_dir.join("D3D12Core.dll");
    if target.exists() && sha256_file_upper(&target).is_ok_and(|h| h == AGILITY_CORE_SHA256) {
        log(format!(
            "[+] D3D12 Agility SDK {AGILITY_VERSION} already verified at {}",
            target.display()
        ));
        return Ok(target);
    }

    let url = format!(
        "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/{AGILITY_VERSION}/microsoft.direct3d.d3d12.{AGILITY_VERSION}.nupkg"
    );
    log(format!(
        "[*] Downloading Microsoft.Direct3D.D3D12 {AGILITY_VERSION} from nuget.org..."
    ));
    let nupkg_part = dest_d3d12_dir.join(format!(
        "microsoft.direct3d.d3d12.{AGILITY_VERSION}.nupkg.part"
    ));
    download_to_file(&url, &nupkg_part)?;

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
    log(format!(
        "[+] Installed D3D12Core.dll ({AGILITY_VERSION}) -> {}",
        target.display()
    ));
    Ok(target)
}

pub fn install_nvidia_streamline(
    darner_home: &Path,
    log: &mut dyn FnMut(String),
) -> Result<PathBuf, String> {
    let sl_dir = darner_home.join("nvidia-sdk").join("Streamline");
    let bin_dir = sl_dir.join("bin").join("x64");
    std::fs::create_dir_all(&bin_dir).map_err(|e| e.to_string())?;

    if STREAMLINE_DLLS.iter().all(|dll| bin_dir.join(dll).exists()) {
        log(format!(
            "[+] NVIDIA Streamline {STREAMLINE_TAG} + DLSS DLLs already installed in {}",
            bin_dir.display()
        ));
        return Ok(bin_dir);
    }

    let url = format!(
        "https://github.com/NVIDIA-RTX/Streamline/releases/download/{STREAMLINE_TAG}/streamline-sdk-{STREAMLINE_TAG}.zip"
    );
    let zip_part = sl_dir.join(format!("streamline-sdk-{STREAMLINE_TAG}.zip.part"));
    log(format!(
        "[*] Downloading NVIDIA Streamline {STREAMLINE_TAG} (DLSS + Reflex + FrameGen) from GitHub..."
    ));
    download_to_file(&url, &zip_part)?;

    let file = File::open(&zip_part).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut extracted_dlls = 0usize;

    for idx in 0..archive.len() {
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
        "[+] Installed & verified {} NVIDIA Streamline/DLSS DLLs -> {}",
        STREAMLINE_DLLS.len(),
        bin_dir.display()
    ));
    Ok(bin_dir)
}

pub fn install_amd_fsr3(
    fidelityfx_dir: &Path,
    log: &mut dyn FnMut(String),
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(fidelityfx_dir).map_err(|e| e.to_string())?;
    let base = format!(
        "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/{FSR_TAG}/Kits/FidelityFX"
    );
    let files = [
        ("amd_fidelityfx_loader_dx12.dll", FSR_LOADER_SHA256),
        ("amd_fidelityfx_framegeneration_dx12.dll", FSR_FG_SHA256),
    ];

    for (name, expected_hash) in files {
        let dest = fidelityfx_dir.join(name);
        if dest.exists() && sha256_file_upper(&dest).is_ok_and(|h| h == expected_hash) {
            log(format!("[+] AMD {name} already verified."));
            continue;
        }
        let part = fidelityfx_dir.join(format!("{name}.part"));
        log(format!(
            "[*] Downloading AMD FidelityFX {name} ({FSR_TAG})..."
        ));
        download_to_file(&format!("{base}/signedbin/{name}"), &part)?;
        let actual = sha256_file_upper(&part)?;
        if actual != expected_hash {
            let _ = std::fs::remove_file(&part);
            return Err(format!(
                "AMD {name} SHA-256 mismatch: expected {expected_hash}, got {actual}"
            ));
        }
        std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    }

    let _ = download_to_file(
        &format!("{base}/docs/license.md"),
        &fidelityfx_dir.join("amd-fidelityfx-license.md"),
    );
    log(format!(
        "[+] AMD FSR 3 SDK verified -> {}",
        fidelityfx_dir.display()
    ));
    Ok(fidelityfx_dir.to_path_buf())
}

pub fn install_mfg_unlocker(
    mfg_dir: &Path,
    log: &mut dyn FnMut(String),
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
    download_to_file(&url, &zip_part)?;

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
    log(format!(
        "[+] MFG Unlocker v{MFG_VERSION} verified -> {}",
        target.display()
    ));
    Ok(target)
}

/// Provisions the complete active stack directly inside the executable:
/// 1) Runtime binary (or repo clone + patches + cargo build when `build_from_source` is set)
/// 2) D3D12 Agility SDK 1.614.1
/// 3) NVIDIA Streamline SDK v2.14.16 + DLSS + FrameGen
/// 4) AMD FidelityFX FSR 3 v2.4.0
/// 5) MFG Unlocker v1.7.2 (optional / RTX 20 & 30)
pub fn provision_full_stack(
    lock: &mut FitLixoLockfile,
    build_from_source: bool,
    include_mfg_unlocker: bool,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let darner_home = resolve_darner_home(lock);
    std::fs::create_dir_all(&darner_home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&lock.data_dir).map_err(|e| e.to_string())?;

    if build_from_source {
        provision_source_and_patches(lock, log)?;
    } else {
        log("[*] Provisioning Darner prebuilt runtime from GitHub Releases...".to_string());
        let (exe_path, tag) = darner_service::download_darner_exe(&lock.darner.darner_dir)?;
        lock.darner.darner_exe_path = Some(exe_path.clone());
        lock.darner.release_tag = tag.clone();
        log(format!("[+] Darner {tag} ready at {}", exe_path.display()));
    }

    let d3d12_dir = lock
        .darner
        .darner_exe_path
        .as_deref()
        .and_then(|p| p.parent())
        .unwrap_or(&lock.darner.darner_dir)
        .join("D3D12");
    install_agility_sdk(&d3d12_dir, log)?;
    install_nvidia_streamline(&darner_home, log)?;
    install_amd_fsr3(&darner_home.join("fidelityfx"), log)?;
    if include_mfg_unlocker {
        install_mfg_unlocker(&darner_home.join("mfg-unlocker"), log)?;
    }

    Ok(())
}

/// Clones the selected runtime repository, applies any local `.patch` stack
/// under `<repo>/patches` or `<source_dir>/patches`, and builds in release mode.
pub fn provision_source_and_patches(
    lock: &mut FitLixoLockfile,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
    let exec = OsCommandExecutor;
    match lock.active_runtime {
        RuntimeBackend::Darner => {
            let dir = lock.darner.darner_dir.clone();
            if !dir.join(".git").exists() {
                log(format!(
                    "[*] Cloning Darner repository {} -> {}...",
                    lock.darner.repo_url,
                    dir.display()
                ));
                git_service::clone_with_mirrors(&exec, &lock.darner.repo_url, &[], &dir)?;
            } else {
                log("[*] Fetching Darner repository updates...".to_string());
                let _ = git_service::fetch_and_compare(&exec, &dir);
            }
            let patches = git_service::discover_patch_files(&dir.join("patches"));
            let patch_refs: Vec<&Path> = patches.iter().map(|p| p.as_path()).collect();
            let applied = git_service::apply_patch_stack(&exec, &dir, &patch_refs)?;
            log(format!(
                "[+] Applied {applied} patch(es) on Darner checkout."
            ));

            log("[*] Compiling Darner in release mode via Cargo...".to_string());
            let jobs = lock.source_layer.build_jobs.to_string();
            let out = exec.run(
                "cargo",
                &["build", "--release", "-p", "darner", "-j", &jobs],
                Some(&dir),
            )?;
            if !out.success {
                return Err(format!("Cargo build failed for Darner: {}", out.stderr));
            }
            let built_exe = dir.join("target").join("release").join("darner.exe");
            if built_exe.exists() {
                lock.darner.darner_exe_path = Some(built_exe.clone());
                log(format!("[+] Compiled Darner -> {}", built_exe.display()));
            }
        }
        RuntimeBackend::XMem => {
            let dir = lock.xmem.xmem_dir.clone();
            if !dir.join(".git").exists() {
                log(format!(
                    "[*] Cloning VIctory-xmem repository {} -> {}...",
                    lock.xmem.repo_url,
                    dir.display()
                ));
                git_service::clone_with_mirrors(&exec, &lock.xmem.repo_url, &[], &dir)?;
            } else {
                log("[*] Updating VIctory-xmem repository...".to_string());
                let _ = git_service::fetch_and_compare(&exec, &dir);
            }
            let patches = git_service::discover_patch_files(&dir.join("patches"));
            log(format!(
                "[+] Found {} upstream patch file(s) in {} (CUDA UVA bypass active on Windows).",
                patches.len(),
                dir.join("patches").display()
            ));
        }
        RuntimeBackend::SourceLayer => {
            let dir = lock.source_layer.source_dir.clone();
            if lock.source_layer.repo_url.trim().is_empty() {
                return Err(
                    "SourceLayer repo_url is empty — set it before building from source."
                        .to_string(),
                );
            }
            if !dir.join(".git").exists() {
                log(format!(
                    "[*] Cloning SourceLayer repository {}...",
                    lock.source_layer.repo_url
                ));
                git_service::clone_with_mirrors(
                    &exec,
                    &lock.source_layer.repo_url,
                    &lock.source_layer.mirror_urls,
                    &dir,
                )?;
            } else {
                let _ = git_service::update_repo(&exec, &dir, true)?;
            }
            let patches = git_service::discover_patch_files(&dir.join("patches"));
            let patch_refs: Vec<&Path> = patches.iter().map(|p| p.as_path()).collect();
            let applied = git_service::apply_patch_stack(&exec, &dir, &patch_refs)?;
            log(format!("[+] Applied {applied} patch(es) on SourceLayer."));

            let build_script = dir.join(&lock.source_layer.build_script_rel);
            if build_script.exists() {
                log(format!(
                    "[*] Executing build script {}...",
                    build_script.display()
                ));
                let jobs = lock.source_layer.build_jobs.to_string();
                let out = exec.run(
                    "powershell",
                    &[
                        "-NoProfile",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-Command",
                        &format!(
                            "$env:CARGO_BUILD_JOBS='{jobs}'; & '{}'",
                            build_script.display()
                        ),
                    ],
                    Some(&dir),
                )?;
                if !out.success {
                    return Err(format!("SourceLayer build script failed: {}", out.stderr));
                }
            }
        }
    }
    Ok(())
}

fn download_to_file(url: &str, dest_part: &Path) -> Result<(), String> {
    if let Some(parent) = dest_part.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let resp = ureq::get(url)
        .set("User-Agent", "fitlixo-studio/0.1.0")
        .call()
        .map_err(|e| format!("HTTP GET failed for {url}: {e}"))?;
    let mut reader = resp.into_reader();
    let mut file = File::create(dest_part).map_err(|e| e.to_string())?;
    std::io::copy(&mut reader, &mut file).map_err(|e| e.to_string())?;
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
