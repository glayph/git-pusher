use crate::models::{FileStatus, LogEntry, LogLevel, PushMode};
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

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
    pub account: String,
}

fn git(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir)
        .args(["-c", "core.quotepath=false"])
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c
}

fn run_git(dir: &Path, args: &[&str], log_tx: &impl Fn(LogEntry), token: Option<&str>) -> Result<String> {
    log_tx(LogEntry::new(LogLevel::Command, format!("$ git {}", args.join(" "))));
    let mut cmd = git(dir);
    if let Some(tok) = token.filter(|t| !t.is_empty()) {
        // The token stays in the environment: not in argv, not in .git/config.
        cmd.args([
            "-c",
            "credential.helper=",
            "-c",
            "credential.https://github.com.helper=!f() { echo username=x-access-token; echo \"password=$GP_TOKEN\"; }; f",
        ])
        .env("GP_TOKEN", tok);
    }
    let output = cmd.args(args).output().context("Git not found in PATH")?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() {
        let err = if stderr.is_empty() { stdout } else { stderr };
        log_tx(LogEntry::new(LogLevel::Error, &err));
        bail!("{err}");
    }
    if !stdout.is_empty() {
        log_tx(LogEntry::new(LogLevel::Info, stdout.clone()));
    }
    Ok(stdout)
}

fn succeeds(dir: &Path, args: &[&str]) -> bool {
    git(dir).args(args).output().map(|o| o.status.success()).unwrap_or(false)
}

/// Paths that .gitignore excludes (`git add` would fail on them).
fn ignored_paths(dir: &Path, files: &[String]) -> std::collections::HashSet<String> {
    let run = || -> std::io::Result<Vec<u8>> {
        let mut child = git(dir)
            .args(["check-ignore", "-z", "--stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().expect("piped");
        let input = files.join("\0") + "\0";
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let out = child.wait_with_output()?;
        let _ = writer.join();
        Ok(out.stdout)
    };
    String::from_utf8_lossy(&run().unwrap_or_default())
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

pub fn is_git_repo(dir: &Path) -> bool {
    dir.join(".git").exists()
}

pub fn read_status(dir: &Path) -> HashMap<String, FileStatus> {
    let mut map = HashMap::new();
    if !is_git_repo(dir) {
        return map;
    }

    let Ok(output) = git(dir)
        .args(["status", "--porcelain=v1", "-z", "-uall", "--ignored=matching"])
        .output()
    else {
        return map;
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut parts = text.split('\0');
    while let Some(item) = parts.next() {
        let (Some(code), Some(path)) = (item.get(0..2), item.get(3..)) else {
            continue;
        };
        if code.contains('R') || code.contains('C') {
            // The old path follows as its own field; a rename deletes it.
            if let Some(old) = parts.next() {
                if code.contains('R') {
                    map.insert(old.to_string(), FileStatus::Deleted);
                }
            }
        }
        let status = match code {
            "??" => FileStatus::Untracked,
            "!!" => FileStatus::Ignored,
            c if c.contains('D') => FileStatus::Deleted,
            c if c.contains('A') || c.contains('R') => FileStatus::Added,
            _ => FileStatus::Modified,
        };
        map.insert(path.to_string(), status);
    }
    map
}

pub fn read_file_diff(dir: &Path, rel_path: &str) -> String {
    if !is_git_repo(dir) {
        return String::new();
    }

    let Ok(output) = git(dir)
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
    let Ok(output) = git(dir)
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
    let output = git(dir)
        .args(["symbolic-ref", "--short", "-q", "HEAD"])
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

pub fn fetch_all(dir: &Path, token: &str, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    run_git(dir, &["fetch", "--all", "--prune"], &log_tx, Some(token))?;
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
    let branch = req.target_branch.as_str();
    let url = req.remote_url.as_str();
    let tok = Some(req.token.as_str());

    if req.selected_files.is_empty() {
        bail!("No files selected");
    }
    if branch.is_empty() || req.remote_name.is_empty() {
        bail!("Remote and branch are required");
    }

    // A dry run only checks access; it must not change the project.
    if req.dry_run {
        let tmp = tempfile::tempdir()?;
        let found = run_git(tmp.path(), &["ls-remote", "--heads", url, branch], &log_tx, tok)?;
        let state = if found.is_empty() { "new branch" } else { "existing branch" };
        for f in &req.selected_files {
            log_tx(LogEntry::new(LogLevel::Info, format!("  {f}")));
        }
        return Ok(format!(
            "Dry run: {} file(s) would go to {branch} ({state}). Nothing changed.",
            req.selected_files.len()
        ));
    }

    if !is_git_repo(dir) {
        run_git(dir, &["init"], &log_tx, None)?;
    }

    let head_ref = format!("refs/heads/{branch}");
    if !succeeds(dir, &["rev-parse", "--verify", "-q", "HEAD"]) {
        // No commits yet (ZIP / plain folder): build on top of the remote history,
        // otherwise GitHub rejects the push as non-fast-forward.
        run_git(dir, &["symbolic-ref", "HEAD", &head_ref], &log_tx, None)?;
        let has_branch = !run_git(dir, &["ls-remote", "--heads", url, &head_ref], &log_tx, tok)?.is_empty();
        let base = if has_branch {
            Some(head_ref.as_str())
        } else if !run_git(dir, &["ls-remote", url, "HEAD"], &log_tx, tok)?.is_empty() {
            Some("HEAD")
        } else {
            None // empty repository
        };
        if let Some(base) = base {
            run_git(dir, &["fetch", url, base], &log_tx, tok)?;
            run_git(dir, &["update-ref", &head_ref, "FETCH_HEAD"], &log_tx, None)?;
            run_git(dir, &["reset", "-q"], &log_tx, None)?;
        }
    } else if current_branch(dir).as_deref() != Some(branch) {
        // Never reset an existing branch.
        if succeeds(dir, &["show-ref", "--verify", "-q", &head_ref]) {
            run_git(dir, &["checkout", branch], &log_tx, None)?;
        } else {
            run_git(dir, &["checkout", "-b", branch], &log_tx, None)?;
        }
    }

    let remotes = run_git(dir, &["remote"], &log_tx, None)?;
    let action = if remotes.lines().any(|l| l.trim() == req.remote_name) { "set-url" } else { "add" };
    run_git(dir, &["remote", action, &req.remote_name, url], &log_tx, None)?;

    let ignored = ignored_paths(dir, &req.selected_files);
    let files: Vec<&str> = req
        .selected_files
        .iter()
        .filter(|f| !ignored.contains(*f))
        .map(String::as_str)
        .collect();
    if files.is_empty() {
        bail!("All selected files are excluded by .gitignore");
    }
    if succeeds(dir, &["rev-parse", "--verify", "-q", "HEAD"]) {
        run_git(dir, &["reset", "-q"], &log_tx, None)?;
    }
    for chunk in files.chunks(50) {
        let mut args = vec!["--literal-pathspecs", "add", "-A", "--"];
        args.extend_from_slice(chunk);
        run_git(dir, &args, &log_tx, None)?;
    }

    // Identity: settings first, then existing git config, then the GitHub account.
    let mut identity = Vec::new();
    for (key, value) in [("user.name", req.author_name.trim()), ("user.email", req.author_email.trim())] {
        let value = if !value.is_empty() {
            value.to_string()
        } else if succeeds(dir, &["config", key]) {
            continue;
        } else if key == "user.name" {
            req.account.clone()
        } else {
            format!("{}@users.noreply.github.com", req.account)
        };
        identity.push(format!("{key}={value}"));
    }

    let nothing_staged = succeeds(dir, &["diff", "--cached", "--quiet"]);
    if !nothing_staged || req.amend {
        let mut args: Vec<&str> = identity.iter().flat_map(|v| ["-c", v.as_str()]).collect();
        args.push("commit");
        if req.amend {
            args.push("--amend");
        }
        args.extend(["-m", req.commit_message.as_str()]);
        if !req.commit_description.trim().is_empty() {
            args.extend(["-m", req.commit_description.trim()]);
        }
        run_git(dir, &args, &log_tx, None)?;
    } else {
        log_tx(LogEntry::new(LogLevel::Warning, "No changes to commit; pushing existing commits"));
    }

    let tag = req.tag_name.as_deref();
    if let Some(tag) = tag {
        run_git(dir, &["tag", "-f", tag], &log_tx, None)?;
    }

    let mut args = vec!["push", "-u"];
    match req.push_mode {
        PushMode::ForceWithLease => args.push("--force-with-lease"),
        PushMode::ForcePush => args.push("--force"),
        _ => {}
    }
    args.extend([req.remote_name.as_str(), branch]);
    run_git(dir, &args, &log_tx, tok)?;

    if let Some(tag) = tag {
        run_git(dir, &["push", &req.remote_name, &format!("refs/tags/{tag}")], &log_tx, tok)?;
    }
    Ok(format!("Pushed to {}/{branch}", req.remote_name))
}
