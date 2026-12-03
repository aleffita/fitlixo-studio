use std::path::{Path, PathBuf};

use chrono::Local;

pub fn backup_saves(saves_dir: &Path) -> Result<PathBuf, String> {
    if !saves_dir.exists() {
        return Err(format!("Saves folder not found: {}", saves_dir.display()));
    }
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let parent = saves_dir.parent().unwrap_or_else(|| Path::new("."));
    let backup_dir = parent.join(format!("saves-backup-{stamp}"));
    copy_dir_recursive(saves_dir, &backup_dir).map_err(|e| e.to_string())?;
    Ok(backup_dir)
}

pub fn migrate_saves(from_dir: &Path, to_dir: &Path) -> Result<Option<PathBuf>, String> {
    if !from_dir.exists() {
        return Err(format!("Source saves not found: {}", from_dir.display()));
    }
    let backup = if to_dir.exists() {
        Some(backup_saves(to_dir)?)
    } else {
        None
    };
    copy_dir_recursive(from_dir, to_dir).map_err(|e| e.to_string())?;
    Ok(backup)
}

pub fn latest_log_file(logs_dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(logs_dir).ok()?;
    entries
        .flatten()
        .filter(|e| e.path().is_file())
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

pub fn summarize_frame_times(log_path: &Path) -> Vec<String> {
    let Ok(content) = std::fs::read_to_string(log_path) else {
        return Vec::new();
    };
    content
        .lines()
        .filter(|l| l.contains("frame times over") || l.contains("fps") || l.contains("0x8007000E"))
        .rev()
        .take(10)
        .map(str::to_string)
        .collect()
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
