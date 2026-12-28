use crate::models::{FileStatus, LogEntry, LogLevel, PushMode};
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

pub struct PushRequest {
    pub project_dir: std::path::PathBuf,
    pub remote_name: String,
    pub remote_url: String,
    pub target_branch: String,
    pub push_mode: PushMode,
    pub commit_message: String,
    pub commit_description: String,
    pub amend: bool,
    pub dry_run: bool,
    pub author_name: String,
    pub author_email: String,
    pub selected_files: Vec<String>,
    pub tag_name: Option<String>,
    pub token: String,
}

fn run_git(
    dir: &Path,
    args: &[&str],
    log_tx: &impl Fn(LogEntry),
    redact_token: Option<&str>,
) -> Result<String> {
    let mut display_cmd = format!("git {}", args.join(" "));
    if let Some(tok) = redact_token {
        if !tok.is_empty() {
            display_cmd = display_cmd.replace(tok, "***");
        }
    }
    log_tx(LogEntry::new(LogLevel::Command, format!("$ {display_cmd}")));

    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .context("Git not found in PATH")?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() {
        let mut err = if stderr.is_empty() { stdout } else { stderr };
        if let Some(tok) = redact_token {
            if !tok.is_empty() {
                err = err.replace(tok, "***");
            }
        }
        log_tx(LogEntry::new(LogLevel::Error, &err));
        bail!("{err}");
    }

    if !stdout.is_empty() {
        let mut msg = stdout.clone();
        if let Some(tok) = redact_token {
            if !tok.is_empty() {
                msg = msg.replace(tok, "***");
            }
        }
        log_tx(LogEntry::new(LogLevel::Info, msg));
    }

    Ok(stdout)
}

pub fn is_git_repo(dir: &Path) -> bool {
    dir.join(".git").exists()
}

pub fn read_status(dir: &Path) -> HashMap<String, FileStatus> {
    let mut map = HashMap::new();
    if !is_git_repo(dir) {
        return map;
    }

    let Ok(output) = Command::new("git")
        .current_dir(dir)
        .args(["status", "--porcelain=v1", "-uall"])
        .output()
    else {
        return map;
    };

    if !output.status.success() {
        return map;
    }

    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        if line.len() < 4 {
            continue;
        }
        let code = &line[0..2];
        let path = line[3..].trim().trim_matches('"').replace('\\', "/");
        let status = match code {
            "??" => FileStatus::Untracked,
            "!!" => FileStatus::Ignored,
            c if c.contains('D') => FileStatus::Deleted,
            c if c.contains('A') => FileStatus::Added,
            _ => FileStatus::Modified,
        };
        map.insert(path, status);
    }
    map
}

pub fn read_file_diff(dir: &Path, rel_path: &str) -> String {
    if !is_git_repo(dir) {
        return String::new();
    }

    let Ok(output) = Command::new("git")
        .current_dir(dir)
        .args(["diff", "HEAD", "--", rel_path])
        .output()
    else {
        return String::new();
    };

    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

pub fn read_history(dir: &Path, limit: usize) -> String {
    if !is_git_repo(dir) {
        return "No git history yet.".to_string();
    }
    let lim = format!("-n{limit}");
    let Ok(output) = Command::new("git")
        .current_dir(dir)
        .args([
            "log",
            &lim,
            "--graph",
            "--pretty=format:%h  %ad  %an  %s",
            "--date=short",
        ])
        .output()
    else {
        return "Failed to read history.".to_string();
    };
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        "No commits yet.".to_string()
    } else {
        text
    }
}

pub fn current_branch(dir: &Path) -> Option<String> {
    if !is_git_repo(dir) {
        return None;
    }
    let output = Command::new("git")
        .current_dir(dir)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()?;
    if output.status.success() {
        let b = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !b.is_empty() {
            return Some(b);
        }
    }
    None
}

fn auth_remote_url(url: &str, token: &str) -> String {
    if token.is_empty() {
        return url.to_string();
    }
    if let Some(rest) = url.strip_prefix("https://") {
        format!("https://x-access-token:{token}@{rest}")
    } else {
        url.to_string()
    }
}

pub fn fetch_all(dir: &Path, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    run_git(dir, &["fetch", "--all", "--prune"], &log_tx, None)?;
    Ok("Fetch complete".to_string())
}

pub fn pull_rebase(dir: &Path, remote: &str, branch: &str, token: &str, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let out = run_git(dir, &["pull", "--rebase", remote, branch], &log_tx, Some(token))?;
    Ok(if out.is_empty() { "Up to date".to_string() } else { out })
}

pub fn stash_push(dir: &Path, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    run_git(dir, &["stash", "push", "-u"], &log_tx, None)?;
    Ok("Stashed changes".to_string())
}

pub fn stash_pop(dir: &Path, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    run_git(dir, &["stash", "pop"], &log_tx, None)?;
    Ok("Applied stash".to_string())
}

pub fn write_gitignore(dir: &Path, template: &str) -> Result<()> {
    let content = match template {
        "rust" => "/target\nCargo.lock\n.env\n*.log\n.DS_Store\n",
        "node" => "node_modules/\ndist/\n.next/\n.env\n.env.*\n*.log\n.DS_Store\n",
        "python" => "__pycache__/\n*.py[cod]\n.venv/\nvenv/\n.env\n*.log\n.DS_Store\n",
        _ => ".env\n.env.*\n*.key\n*.pem\n*.log\nnode_modules/\ntarget/\ndist/\n.DS_Store\nThumbs.db\n",
    };
    let path = dir.join(".gitignore");
    fs::write(path, content).context("Failed to write .gitignore")
}

pub fn execute_push(req: &PushRequest, log_tx: impl Fn(LogEntry)) -> Result<String> {
    let dir = &req.project_dir;

    if !is_git_repo(dir) {
        run_git(dir, &["init", "-b", &req.target_branch], &log_tx, None)?;
    }

    if !req.author_name.trim().is_empty() {
        run_git(dir, &["config", "user.name", req.author_name.trim()], &log_tx, None)?;
    }
    if !req.author_email.trim().is_empty() {
        run_git(dir, &["config", "user.email", req.author_email.trim()], &log_tx, None)?;
    }

    let curr = current_branch(dir).unwrap_or_default();
    if curr != req.target_branch {
        let _ = run_git(dir, &["checkout", "-B", &req.target_branch], &log_tx, None);
    }

    let remotes_out = run_git(dir, &["remote"], &log_tx, None).unwrap_or_default();
    if remotes_out.lines().any(|l| l.trim() == req.remote_name) {
        run_git(dir, &["remote", "set-url", &req.remote_name, &req.remote_url], &log_tx, None)?;
    } else {
        run_git(dir, &["remote", "add", &req.remote_name, &req.remote_url], &log_tx, None)?;
    }

    if req.selected_files.is_empty() {
        bail!("No files selected");
    }

    if req.dry_run {
        log_tx(LogEntry::new(
            LogLevel::Info,
            format!("[dry-run] {} file(s) -> {}", req.selected_files.len(), req.commit_message),
        ));
    } else {
        run_git(dir, &["reset"], &log_tx, None).ok();
        for chunk in req.selected_files.chunks(50) {
            let mut args = vec!["add", "--"];
            for f in chunk {
                args.push(f.as_str());
            }
            run_git(dir, &args, &log_tx, None)?;
        }

        let mut commit_args = vec!["commit"];
        if req.amend {
            commit_args.push("--amend");
        }
        commit_args.push("-m");
        commit_args.push(&req.commit_message);
        if !req.commit_description.trim().is_empty() {
            commit_args.push("-m");
            commit_args.push(req.commit_description.trim());
        }
        if let Err(e) = run_git(dir, &commit_args, &log_tx, None) {
            if !e.to_string().to_lowercase().contains("nothing to commit") {
                return Err(e);
            }
        }
    }

    if let Some(tag) = req.tag_name.as_deref() {
        if !tag.trim().is_empty() && !req.dry_run {
            run_git(dir, &["tag", "-f", tag.trim()], &log_tx, None)?;
        }
    }

    let auth_url = auth_remote_url(&req.remote_url, &req.token);
    let mut push_args = vec!["push", "-u"];
    if req.dry_run {
        push_args.push("--dry-run");
    }
    match req.push_mode {
        PushMode::ForceWithLease => push_args.push("--force-with-lease"),
        PushMode::ForcePush => push_args.push("--force"),
        PushMode::DirectPush | PushMode::NewBranchWithPr => {}
    }
    push_args.push(&auth_url);
    push_args.push(&req.target_branch);

    run_git(dir, &push_args, &log_tx, Some(&req.token))?;

    if let Some(tag) = req.tag_name.as_deref() {
        if !tag.trim().is_empty() {
            let mut tag_args = vec!["push"];
            if req.dry_run {
                tag_args.push("--dry-run");
            }
            tag_args.push(&auth_url);
            tag_args.push(tag.trim());
            run_git(dir, &tag_args, &log_tx, Some(&req.token))?;
        }
    }

    let summary = if req.dry_run {
        format!("Dry run ok ({})", req.target_branch)
    } else {
        format!("Pushed {} file(s) -> {}/{}", req.selected_files.len(), req.remote_name, req.target_branch)
    };
    log_tx(LogEntry::new(LogLevel::Success, &summary));
    Ok(summary)
}
