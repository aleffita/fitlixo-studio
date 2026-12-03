use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBindings {
    pub entries: BTreeMap<String, String>,
}

impl Default for KeyBindings {
    fn default() -> Self {
        let mut entries = BTreeMap::new();
        entries.insert("Sensitivity".into(), "0.135".into());
        entries.insert("MoveUp".into(), "W".into());
        entries.insert("MoveDown".into(), "S".into());
        entries.insert("MoveLeft".into(), "A".into());
        entries.insert("MoveRight".into(), "D".into());
        entries.insert("RT".into(), "Mouse1".into());
        entries.insert("LT".into(), "Mouse2".into());
        entries.insert("A".into(), "Shift, Enter".into());
        entries.insert("B".into(), "R, Backspace".into());
        entries.insert("X".into(), "Space".into());
        entries.insert("Y".into(), "F".into());
        entries.insert("LB".into(), "Tab".into());
        entries.insert("RB".into(), "Q".into());
        entries.insert("LS".into(), "Ctrl".into());
        entries.insert("RS".into(), "Mouse3".into());
        entries.insert("Menu".into(), "Esc".into());
        entries.insert("View".into(), "V".into());
        entries.insert("DpadUp".into(), "Up".into());
        entries.insert("DpadDown".into(), "Down".into());
        entries.insert("DpadLeft".into(), "Left".into());
        entries.insert("DpadRight".into(), "Right".into());
        Self { entries }
    }
}

impl KeyBindings {
    pub fn default_path(darner_home: Option<&Path>) -> PathBuf {
        if let Some(home) = darner_home {
            return home.join("bindings.ini");
        }
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        local.join("darner").join("bindings.ini")
    }

    pub fn load_from_file(path: &Path) -> Self {
        let mut b = Self::default();
        let Ok(raw) = std::fs::read_to_string(path) else {
            return b;
        };
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                b.entries.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        b
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = String::from("# FitLixo Studio / Darner Key Bindings\n");
        for (k, v) in &self.entries {
            out.push_str(&format!("{k} = {v}\n"));
        }
        std::fs::write(path, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bindings_round_trip() {
        let dir = std::env::temp_dir().join(format!("fitlixo-bind-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bindings.ini");

        let mut kb = KeyBindings::default();
        kb.entries.insert("Jump".into(), "Space".into());
        kb.save_to_file(&file).unwrap();

        let loaded = KeyBindings::load_from_file(&file);
        assert_eq!(loaded.entries.get("MoveUp").map(String::as_str), Some("W"));
        assert_eq!(
            loaded.entries.get("Jump").map(String::as_str),
            Some("Space")
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
