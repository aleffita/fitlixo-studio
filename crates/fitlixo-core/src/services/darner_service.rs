use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::domain::encrypted_blob::{decrypt_blob, decrypt_blob_with_manifest_json};

pub const DARNER_RELEASES_API: &str =
    "https://api.github.com/repos/aleffita/fitlixo-studio/releases/latest";

#[derive(Debug, Clone, Deserialize)]
pub struct DarnerReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DarnerReleaseInfo {
    pub tag_name: String,
    pub name: String,
    pub html_url: String,
    pub assets: Vec<DarnerReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DarnerSdkStatus {
    pub darner_exe_present: bool,
    pub agility_d3d12_present: bool,
    pub fsr3_present: bool,
}

pub fn check_darner_status(darner_exe: &Path) -> DarnerSdkStatus {
    let darner_exe_present = darner_exe.exists();
    let parent = darner_exe.parent().unwrap_or_else(|| Path::new("."));
    let agility_d3d12_present = parent.join("D3D12").join("D3D12Core.dll").exists();
    let fsr3_present = parent
        .join("fidelityfx")
        .join("amd_fidelityfx_framegeneration_dx12.dll")
        .exists()
        || parent
            .join("amd_fidelityfx_framegeneration_dx12.dll")
            .exists();

    DarnerSdkStatus {
        darner_exe_present,
        agility_d3d12_present,
        fsr3_present,
    }
}

/// The sentinel line the patched runtime (config contract, patch 0006)
/// prints once its bridge materializes the `[fitlixo]` block.
pub const CONFIG_CONTRACT_SENTINEL: &str = "fitlixo config:";

/// Whether the deployed runtime understands the config artifact contract:
/// the probe writes a minimal `[fitlixo]` artifact to a temp file, runs
/// `--version` with `DARNER_CONFIG` pointing at it, and looks for the
/// sentinel on stdout. A runtime older than the contract fails the parse
/// (`unknown field 'fitlixo'`) or prints nothing — either way `false`, and
/// the caller refuses with the deploy instruction instead of a cryptic
/// mid-preload error. Missing exe / spawn failure: `false`.
pub fn probe_config_contract(darner_exe: &Path) -> bool {
    if !darner_exe.exists() {
        return false;
    }
    let probe_dir = std::env::temp_dir().join(format!(
        "fitlixo-contract-probe-{}",
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&probe_dir);
    let probe_cfg = probe_dir.join("darner.toml");
    let written = std::fs::write(
        &probe_cfg,
        concat!(
            "[paths]\n",
            "cache_dir = \"./cache\"\n",
            "data_dir = \"./data\"\n",
            "\n[fitlixo]\n",
            "\n[fitlixo.extra]\n",
            "DARNER_CONTRACT_PROBE = \"1\"\n",
        ),
    );
    if written.is_err() {
        return false;
    }
    let out = std::process::Command::new(darner_exe)
        .arg("--version")
        .env("DARNER_CONFIG", &probe_cfg)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output();
    let _ = std::fs::remove_file(&probe_cfg);
    let _ = std::fs::remove_dir(&probe_dir);
    let Ok(out) = out else {
        return false;
    };
    String::from_utf8_lossy(&out.stdout).contains(CONFIG_CONTRACT_SENTINEL)
}

pub fn fetch_latest_darner_release() -> Result<DarnerReleaseInfo, String> {
    let resp = ureq::get(DARNER_RELEASES_API)
        .set("User-Agent", "fitlixo-studio/0.1.0")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("GitHub API request failed: {e}"))?;
    resp.into_json::<DarnerReleaseInfo>()
        .map_err(|e| format!("Failed to parse Darner release JSON: {e}"))
}

pub fn download_darner_exe(dest_dir: &Path) -> Result<(PathBuf, String), String> {
    download_darner_exe_with_progress(
        dest_dir,
        &std::sync::atomic::AtomicBool::new(false),
        |_, _| {},
    )
}

pub fn download_darner_exe_with_progress(
    dest_dir: &Path,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_bytes: impl FnMut(u64, Option<u64>),
) -> Result<(PathBuf, String), String> {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;

    let release = fetch_latest_darner_release()?;
    let (asset, is_encrypted_blob) = if let Some(flx) = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("darner-patched.flx"))
    {
        (flx, true)
    } else if let Some(patched_exe) = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("darner-patched.exe"))
    {
        (patched_exe, false)
    } else if let Some(exe) = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("darner.exe"))
    {
        (exe, false)
    } else {
        return Err(format!(
            "No patched runtime artifact in release {}",
            release.tag_name
        ));
    };

    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let dest_exe = dest_dir.join("darner.exe");
    let tmp_dl = dest_dir.join(if is_encrypted_blob {
        "darner-patched.flx.part"
    } else {
        "darner.exe.part"
    });

    let resp = ureq::get(&asset.browser_download_url)
        .set("User-Agent", "fitlixo-studio/0.1.0")
        .call()
        .map_err(|e| format!("Failed to download {}: {e}", asset.name))?;
    let total_bytes = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .or(Some(asset.size));
    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(&tmp_dl).map_err(|e| e.to_string())?;

    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&tmp_dl);
            return Err("Cancelled by user.".to_string());
        }
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        downloaded += n as u64;
        if downloaded - last_reported >= 256 * 1024 {
            on_bytes(downloaded, total_bytes);
            last_reported = downloaded;
        }
    }
    on_bytes(downloaded, total_bytes);
    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    if is_encrypted_blob {
        let sealed = std::fs::read(&tmp_dl).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp_dl);
        let plain = if let Some(kc_asset) = release
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("keychain.json"))
            && let Ok(kc_resp) = ureq::get(&kc_asset.browser_download_url)
                .set("User-Agent", "fitlixo-studio/0.1.0")
                .call()
            && let Ok(kc_json) = kc_resp.into_string()
        {
            decrypt_blob_with_manifest_json(&sealed, &kc_json)?
        } else {
            decrypt_blob(&sealed)?
        };
        std::fs::write(&dest_exe, plain).map_err(|e| e.to_string())?;
    } else {
        std::fs::rename(&tmp_dl, &dest_exe).map_err(|e| e.to_string())?;
    }
    Ok((dest_exe, release.tag_name))
}
