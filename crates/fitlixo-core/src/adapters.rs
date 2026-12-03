use std::path::Path;
use std::process::Command;

use crate::ports::{CommandExecutor, CommandOutput};

#[derive(Debug, Default, Clone, Copy)]
pub struct OsCommandExecutor;

impl CommandExecutor for OsCommandExecutor {
    fn run(
        &self,
        program: &str,
        args: &[&str],
        cwd: Option<&Path>,
    ) -> Result<CommandOutput, String> {
        let mut cmd = Command::new(program);
        cmd.args(args);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to spawn {program}: {e}"))?;
        Ok(CommandOutput {
            success: out.status.success(),
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
        })
    }

    fn exists(&self, program: &str) -> bool {
        #[cfg(target_os = "windows")]
        let probe = Command::new("where").arg(program).output();
        #[cfg(not(target_os = "windows"))]
        let probe = Command::new("which").arg(program).output();
        probe.is_ok_and(|o| o.status.success())
    }
}
