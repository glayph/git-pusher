use crate::models::{FileStatus, LogEntry, LogLevel, PushMode};
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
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
        .context("Failed to execute `git`. Ensure Git is installed and in your PATH.")?;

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
        return "Not an initialized Git repository yet. Diff will appear after first commit or clone.".to_string();
    }

    let Ok(output) = Command::new("git")
        .current_dir(dir)
        .args(["diff", "HEAD", "--", rel_path])
        .output()
    else {
        return "Could not run `git diff`.".to_string();
    };

    let diff = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if diff.is_empty() {
        "No uncommitted line diff against HEAD (file may be new or unchanged).".to_string()
    } else {
        diff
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

/// Injects token safely into an HTTPS GitHub URL only in-memory for the push command.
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

    // Ensure target branch exists and is checked out
    let curr = current_branch(dir).unwrap_or_default();
    if curr != req.target_branch {
        let switch_res = run_git(dir, &["checkout", "-B", &req.target_branch], &log_tx, None);
        if let Err(e) = switch_res {
            log_tx(LogEntry::new(LogLevel::Warning, format!("Branch checkout note: {e}")));
        }
    }

    // Configure clean remote URL (without embedding token on disk)
    let remotes_out = run_git(dir, &["remote"], &log_tx, None).unwrap_or_default();
    if remotes_out.lines().any(|l| l.trim() == req.remote_name) {
        run_git(dir, &["remote", "set-url", &req.remote_name, &req.remote_url], &log_tx, None)?;
    } else {
        run_git(dir, &["remote", "add", &req.remote_name, &req.remote_url], &log_tx, None)?;
    }

    if req.selected_files.is_empty() {
        bail!("No files selected to commit and push.");
    }

    if req.dry_run {
        log_tx(LogEntry::new(
            LogLevel::Info,
            format!(
                "[DRY RUN] Would stage {} file(s) and commit with message: \"{}\"",
                req.selected_files.len(),
                req.commit_message
            ),
        ));
    } else {
        // Stage selected files in chunks to avoid CLI argument length limits
        run_git(dir, &["reset"], &log_tx, None).ok();
        for chunk in req.selected_files.chunks(50) {
            let mut args = vec!["add", "--"];
            for f in chunk {
                args.push(f.as_str());
            }
            run_git(dir, &args, &log_tx, None)?;
        }

        // Check if there is anything staged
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
        match run_git(dir, &commit_args, &log_tx, None) {
            Ok(_) => {}
            Err(e) => {
                let msg = e.to_string().to_lowercase();
                if msg.contains("nothing to commit") {
                    log_tx(LogEntry::new(
                        LogLevel::Warning,
                        "Nothing new to commit — proceeding with push of existing commits.",
                    ));
                } else {
                    return Err(e);
                }
            }
        }
    }

    // Create optional tag
    if let Some(tag) = req.tag_name.as_deref() {
        if !tag.trim().is_empty() && !req.dry_run {
            run_git(dir, &["tag", "-f", tag.trim()], &log_tx, None)?;
        }
    }

    // Build authenticated push URL (never persisted to .git/config)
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
        format!("Dry run succeeded for branch '{}'. No remote changes made.", req.target_branch)
    } else {
        format!(
            "Successfully pushed {} file(s) to {}/{} ({}).",
            req.selected_files.len(),
            req.remote_name,
            req.target_branch,
            req.push_mode.label()
        )
    };
    log_tx(LogEntry::new(LogLevel::Success, &summary));
    Ok(summary)
}
