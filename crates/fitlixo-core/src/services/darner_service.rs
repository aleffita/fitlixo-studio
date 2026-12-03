use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const DARNER_RELEASES_API: &str =
    "https://api.github.com/repos/tyr0nsur/Darner/releases/latest";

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
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("darner.exe"))
        .ok_or_else(|| format!("No darner.exe asset in release {}", release.tag_name))?;

    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let dest_exe = dest_dir.join("darner.exe");
    let tmp_exe = dest_dir.join("darner.exe.part");

    let resp = ureq::get(&asset.browser_download_url)
        .set("User-Agent", "fitlixo-studio/0.1.0")
        .call()
        .map_err(|e| format!("Failed to download darner.exe: {e}"))?;
    let total_bytes = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .or(Some(asset.size));
    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(&tmp_exe).map_err(|e| e.to_string())?;

    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&tmp_exe);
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

    std::fs::rename(&tmp_exe, &dest_exe).map_err(|e| e.to_string())?;
    Ok((dest_exe, release.tag_name))
}
