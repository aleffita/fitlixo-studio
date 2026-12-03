use std::path::Path;

use crate::ports::CommandExecutor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoStatus {
    pub exists: bool,
    pub head_short: String,
    pub branch: String,
    pub dirty: bool,
    pub commits_behind: u32,
}

pub fn inspect_repo(exec: &dyn CommandExecutor, repo_dir: &Path) -> RepoStatus {
    if !repo_dir.join(".git").exists() {
        return RepoStatus {
            exists: false,
            head_short: "none".to_string(),
            branch: "none".to_string(),
            dirty: false,
            commits_behind: 0,
        };
    }

    let head_short = git_stdout(exec, repo_dir, &["rev-parse", "--short", "HEAD"])
        .unwrap_or_else(|| "unknown".to_string());
    let branch = git_stdout(exec, repo_dir, &["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap_or_else(|| "main".to_string());
    let dirty = git_stdout(exec, repo_dir, &["status", "--porcelain"])
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let behind_str = git_stdout(
        exec,
        repo_dir,
        &["rev-list", "--count", "HEAD..origin/main"],
    )
    .or_else(|| {
        git_stdout(
            exec,
            repo_dir,
            &["rev-list", "--count", "HEAD..origin/master"],
        )
    })
    .unwrap_or_else(|| "0".to_string());
    let commits_behind = behind_str.trim().parse::<u32>().unwrap_or(0);

    RepoStatus {
        exists: true,
        head_short,
        branch,
        dirty,
        commits_behind,
    }
}

pub fn fetch_and_compare(
    exec: &dyn CommandExecutor,
    repo_dir: &Path,
) -> Result<RepoStatus, String> {
    if !repo_dir.join(".git").exists() {
        return Err(format!("Not a git repository: {}", repo_dir.display()));
    }
    let out = exec.run("git", &["fetch", "origin", "--prune"], Some(repo_dir))?;
    if !out.success {
        return Err(format!("git fetch failed: {}", out.stderr));
    }
    Ok(inspect_repo(exec, repo_dir))
}

pub fn clone_with_mirrors(
    exec: &dyn CommandExecutor,
    primary_url: &str,
    mirrors: &[String],
    target_dir: &Path,
) -> Result<String, String> {
    if let Some(parent) = target_dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut candidates = Vec::with_capacity(1 + mirrors.len());
    candidates.push(primary_url.to_string());
    candidates.extend(mirrors.iter().cloned());

    let target_str = target_dir.display().to_string();
    let mut last_err = String::new();
    for url in candidates {
        let out = exec.run("git", &["clone", "--depth", "1", &url, &target_str], None)?;
        if out.success {
            return Ok(url);
        }
        last_err = out.stderr;
    }
    Err(format!("All clone URLs failed: {last_err}"))
}

pub fn update_repo(
    exec: &dyn CommandExecutor,
    repo_dir: &Path,
    use_rebase: bool,
) -> Result<String, String> {
    if !repo_dir.join(".git").exists() {
        return Err(format!("Repository not cloned at {}", repo_dir.display()));
    }
    let _ = fetch_and_compare(exec, repo_dir)?;
    if use_rebase {
        let out = exec.run(
            "git",
            &[
                "-c",
                "user.name=local",
                "-c",
                "user.email=local@localhost",
                "rebase",
                "origin/main",
            ],
            Some(repo_dir),
        )?;
        if !out.success {
            let _ = exec.run("git", &["rebase", "--abort"], Some(repo_dir));
            return Err(format!("Rebase conflict (aborted cleanly): {}", out.stderr));
        }
        Ok("Rebased cleanly onto origin/main".to_string())
    } else {
        let out = exec.run("git", &["pull", "--ff-only"], Some(repo_dir))?;
        if !out.success {
            return Err(format!("Fast-forward pull failed: {}", out.stderr));
        }
        Ok("Fast-forwarded to origin/main".to_string())
    }
}

fn git_stdout(exec: &dyn CommandExecutor, repo_dir: &Path, args: &[&str]) -> Option<String> {
    let out = exec.run("git", args, Some(repo_dir)).ok()?;
    if !out.success {
        return None;
    }
    Some(out.stdout.trim().to_string())
}
