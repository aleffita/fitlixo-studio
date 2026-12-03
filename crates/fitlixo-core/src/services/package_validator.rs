use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageValidation {
    pub dir: PathBuf,
    pub exe_name: Option<String>,
    pub has_microsoft_game_config: bool,
    pub dll_count: usize,
    pub rpf_count: usize,
    pub is_valid: bool,
}

/// Validates the user's selected game folder:
/// requires an `.exe` entrypoint alongside either `.rpf` archives / `pack/`,
/// sibling `.dll` runtime files, or `MicrosoftGame.config` (no Microsoft GDK SDK needed).
pub fn validate_package_dir(dir: &Path) -> PackageValidation {
    let resolved = if dir.is_file() {
        dir.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| dir.to_path_buf())
    } else {
        dir.to_path_buf()
    };

    let has_microsoft_game_config = resolved.join("MicrosoftGame.config").exists();
    let has_pack_dir = resolved.join("pack").is_dir();
    let mut exe_name: Option<String> = None;
    let mut dll_count = 0usize;
    let mut rpf_count = 0usize;

    if let Ok(entries) = std::fs::read_dir(&resolved) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("exe") && exe_name.is_none() {
                    exe_name = p.file_name().and_then(|n| n.to_str()).map(str::to_string);
                } else if ext.eq_ignore_ascii_case("dll") {
                    dll_count += 1;
                } else if ext.eq_ignore_ascii_case("rpf") {
                    rpf_count += 1;
                }
            }
        }
    }

    let is_valid = exe_name.is_some()
        && (has_microsoft_game_config || dll_count >= 1 || rpf_count >= 1 || has_pack_dir);
    PackageValidation {
        dir: resolved,
        exe_name,
        has_microsoft_game_config,
        dll_count,
        rpf_count,
        is_valid,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DxCacheStatus {
    pub cache_dir: PathBuf,
    pub largest_nvph_bytes: u64,
    pub near_4gb_limit: bool,
}

pub fn check_nvidia_dxcache() -> Option<DxCacheStatus> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")?;
    let cache_dir = PathBuf::from(local_app_data).join("NVIDIA").join("DXCache");
    if !cache_dir.exists() {
        return None;
    }
    let mut largest: u64 = 0;
    if let Ok(entries) = std::fs::read_dir(&cache_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("nvph"))
                && let Ok(meta) = entry.metadata()
            {
                largest = largest.max(meta.len());
            }
        }
    }
    const THRESHOLD_3_8_GIB: u64 = 3_800 * 1024 * 1024;
    Some(DxCacheStatus {
        cache_dir,
        largest_nvph_bytes: largest,
        near_4gb_limit: largest >= THRESHOLD_3_8_GIB,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_generic_gdk_package_vs_lone_exe() {
        let dir = std::env::temp_dir().join(format!("fitlixo-pkg-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("app.exe"), b"").unwrap();

        let partial = validate_package_dir(&dir);
        assert!(!partial.is_valid);

        std::fs::write(dir.join("MicrosoftGame.config"), b"<Game/>").unwrap();
        std::fs::write(dir.join("runtime.dll"), b"").unwrap();

        let whole = validate_package_dir(&dir);
        assert!(whole.is_valid);
        assert_eq!(whole.exe_name.as_deref(), Some("app.exe"));
        assert_eq!(whole.dll_count, 1);

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
