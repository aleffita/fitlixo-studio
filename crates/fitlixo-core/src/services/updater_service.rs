use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const STUDIO_RELEASES_API: &str =
    "https://api.github.com/repos/aleffita/fitlixo-studio/releases/latest";

#[derive(Debug, Clone, Deserialize)]
pub struct GithubAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    pub name: String,
    pub html_url: String,
    pub assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FitLixoMasterManifest {
    pub schema_version: u32,
    pub rollout_epoch: u32,
    pub issuer: String,
    pub root_thumbprint_sha1: String,
    pub root_sha256: String,
    pub leaf_thumbprint_sha1: String,
    pub leaf_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
}

pub fn check_for_studio_update(current_version: &str) -> Result<UpdateCheckResult, String> {
    let resp = ureq::get(STUDIO_RELEASES_API)
        .set("User-Agent", "fitlixo-studio/0.1.0")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Failed to query GitHub Releases: {e}"))?;
    let release: GithubRelease = resp
        .into_json()
        .map_err(|e| format!("Invalid release JSON: {e}"))?;

    let latest_clean = release.tag_name.trim_start_matches('v');
    let cur = Version::parse(current_version.trim_start_matches('v'))
        .map_err(|e| format!("Invalid current semver: {e}"))?;
    let lat = Version::parse(latest_clean).map_err(|e| format!("Invalid latest semver: {e}"))?;

    Ok(UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: latest_clean.to_string(),
        update_available: lat > cur,
        release_url: release.html_url,
    })
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn verify_sha256_sums(
    sums_text: &str,
    filename: &str,
    actual_bytes: &[u8],
) -> Result<(), String> {
    let actual_hex = sha256_bytes(actual_bytes);
    for line in sums_text.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(hash), Some(name)) = (parts.next(), parts.next())
            && name.trim_start_matches('*') == filename
        {
            if hash.eq_ignore_ascii_case(&actual_hex) {
                return Ok(());
            }
            return Err(format!(
                "SHA-256 mismatch for {filename}: expected {hash}, got {actual_hex}"
            ));
        }
    }
    Err(format!("Entry {filename} not found in SHA256SUMS.txt"))
}
