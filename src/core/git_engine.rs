use crate::core::patch::{PatchApplyMethod, PatchTarget};
use crate::models::{
    BranchInfo, CommitDetail, CommitEntry, FileEntry, FileStatus, LogEntry, LogLevel, PushMode,
};
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct PushRequest {
    pub project_dir: PathBuf,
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

pub struct PatchApplyRequest {
    pub patch_paths: Vec<PathBuf>,
    pub target: PatchTarget,
    pub local_dir: Option<PathBuf>,
    pub remote_name: String,
    pub remote_url: String,
    pub default_branch: String,
    pub target_branch: String,
    pub push_mode: PushMode,
    pub method: PatchApplyMethod,
    pub strip_level: u8,
    pub three_way: bool,
    pub ignore_whitespace: bool,
    pub reverse: bool,
    pub commit_message: String,
    pub commit_description: String,
    pub amend: bool,
    pub dry_run: bool,
    pub local_only_no_push: bool,
    pub author_name: String,
    pub author_email: String,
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

pub fn read_full_diff(dir: &Path) -> String {
    if !is_git_repo(dir) {
        return String::new();
    }

    let Ok(output) = git(dir).args(["diff", "HEAD"]).output() else {
        return String::new();
    };

    String::from_utf8_lossy(&output.stdout).to_string()
}

pub fn read_commits(dir: &Path, limit: usize) -> Vec<CommitEntry> {
    if !is_git_repo(dir) {
        return Vec::new();
    }
    let lim = format!("-n{limit}");
    let Ok(output) = git(dir)
        .args([
            "log",
            &lim,
            "--date=short",
            "--pretty=format:%H%x1f%h%x1f%an%x1f%ae%x1f%ad%x1f%s%x1e",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let mut commits = Vec::new();
    for rec in raw.split('\x1e') {
        let rec = rec.trim();
        if rec.is_empty() {
            continue;
        }
        let mut fields = rec.split('\x1f');
        let (Some(full_sha), Some(short_sha), Some(author), Some(email), Some(date), Some(subject)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        commits.push(CommitEntry {
            full_sha: full_sha.to_string(),
            short_sha: short_sha.to_string(),
            author: author.to_string(),
            email: email.to_string(),
            date: date.to_string(),
            subject: subject.to_string(),
        });
    }
    commits
}

pub fn read_commit_detail(dir: &Path, sha: &str) -> CommitDetail {
    if !is_git_repo(dir) {
        return CommitDetail {
            full_sha: sha.to_string(),
            body: String::new(),
            files: Vec::new(),
            diff: String::new(),
        };
    }

    let body = git(dir)
        .args(["show", "-s", "--pretty=format:%B", sha])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let files = git(dir)
        .args(["diff-tree", "--no-commit-id", "--name-status", "-r", "--root", sha])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|line| {
                    let mut parts = line.split('\t');
                    let status = parts.next()?.trim();
                    let path = parts.next()?.trim();
                    Some((status.to_string(), path.to_string()))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let diff = git(dir)
        .args(["show", "--format=", "--unified=3", sha])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    CommitDetail {
        full_sha: sha.to_string(),
        body,
        files,
        diff,
    }
}

pub fn export_commit_patch(dir: &Path, sha: &str) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let output = git(dir)
        .args(["format-patch", "-1", "--stdout", sha])
        .output()
        .context("Git not found in PATH")?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        bail!("Failed to generate patch: {err}");
    }
    let patch_text = String::from_utf8_lossy(&output.stdout).to_string();
    if patch_text.trim().is_empty() {
        bail!("Commit produced an empty patch");
    }
    Ok(patch_text)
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

pub fn suggest_commit_message_for_files(files: &[FileEntry]) -> String {
    let selected: Vec<&FileEntry> = files.iter().filter(|f| f.selected).collect();
    if selected.is_empty() {
        return "chore: update files".to_string();
    }
    if selected.len() == 1 {
        let f = selected[0];
        let verb = match f.status {
            FileStatus::Added | FileStatus::Untracked => "add",
            FileStatus::Deleted => "remove",
            _ => "update",
        };
        let prefix = if f.status == FileStatus::Added || f.status == FileStatus::Untracked {
            "feat"
        } else {
            "chore"
        };
        return format!("{prefix}: {verb} {}", f.rel_path);
    }

    let added = selected
        .iter()
        .filter(|f| matches!(f.status, FileStatus::Added | FileStatus::Untracked))
        .count();
    let deleted = selected
        .iter()
        .filter(|f| f.status == FileStatus::Deleted)
        .count();
    let modified = selected
        .iter()
        .filter(|f| f.status == FileStatus::Modified)
        .count();

    let scope = selected
        .iter()
        .filter_map(|f| f.rel_path.split('/').next())
        .next()
        .filter(|s| selected.iter().all(|f| f.rel_path.starts_with(s)));

    let (prefix, action) = if added == selected.len() {
        ("feat", "add")
    } else if deleted == selected.len() {
        ("chore", "remove")
    } else if modified == selected.len() {
        ("fix", "update")
    } else {
        ("chore", "update")
    };

    match scope {
        Some(sc) => format!("{prefix}({sc}): {action} {} files", selected.len()),
        None => format!("{prefix}: {action} {} files", selected.len()),
    }
}

fn build_identity_args(dir: &Path, author_name: &str, author_email: &str, account: &str) -> Vec<String> {
    let mut identity = Vec::new();
    for (key, value) in [("user.name", author_name.trim()), ("user.email", author_email.trim())] {
        let value = if !value.is_empty() {
            value.to_string()
        } else if succeeds(dir, &["config", key]) {
            continue;
        } else if key == "user.name" {
            if account.is_empty() {
                "GitPush Studio".to_string()
            } else {
                account.to_string()
            }
        } else if account.is_empty() {
            "user@users.noreply.github.com".to_string()
        } else {
            format!("{account}@users.noreply.github.com")
        };
        identity.push(format!("{key}={value}"));
    }
    identity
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
    let identity = build_identity_args(dir, &req.author_name, &req.author_email, &req.account);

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

/// Apply one or more `.patch`/`.diff` files onto either a temporary shallow clone of the
/// selected GitHub repository or the loaded local repository, then optionally commit & push.
pub fn execute_patch_push(req: &PatchApplyRequest, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if req.patch_paths.is_empty() {
        bail!("No patch files loaded");
    }
    for p in &req.patch_paths {
        if !p.exists() {
            bail!("Patch file not found: {}", p.display());
        }
    }

    let branch = req.target_branch.trim();
    let tok = Some(req.token.as_str());
    let strip_flag = format!("-p{}", req.strip_level);

    // Keep TempDir alive for the full duration when cloning remotely.
    let (_tmp_guard, work_dir): (Option<tempfile::TempDir>, PathBuf) = match req.target {
        PatchTarget::RemoteClone => {
            if req.remote_url.trim().is_empty() {
                bail!("Select a repository first");
            }
            if branch.is_empty() || req.remote_name.trim().is_empty() {
                bail!("Remote and branch are required");
            }
            let tmp = tempfile::tempdir().context("Failed to create temp directory for patch")?;
            let clone_dir = tmp.path().join("repo");
            let clone_dir_str = clone_dir.to_string_lossy().to_string();

            // Check if the target branch exists on remote; if not, clone default_branch and branch off it.
            let target_ref = format!("refs/heads/{branch}");
            let remote_has_branch = !run_git(
                tmp.path(),
                &["ls-remote", "--heads", req.remote_url.as_str(), &target_ref],
                &log_tx,
                tok,
            )?
            .is_empty();

            let base_branch = if remote_has_branch {
                branch
            } else if !req.default_branch.trim().is_empty() {
                req.default_branch.trim()
            } else {
                "main"
            };

            log_tx(LogEntry::new(
                LogLevel::Info,
                format!("Shallow-cloning {base_branch} into temporary workspace..."),
            ));
            run_git(
                tmp.path(),
                &[
                    "clone",
                    "--depth",
                    "1",
                    "--branch",
                    base_branch,
                    req.remote_url.as_str(),
                    &clone_dir_str,
                ],
                &log_tx,
                tok,
            )?;

            if !req.dry_run && !remote_has_branch {
                run_git(&clone_dir, &["checkout", "-b", branch], &log_tx, None)?;
            }

            if req.remote_name.trim() != "origin" {
                let remotes = run_git(&clone_dir, &["remote"], &log_tx, None)?;
                let action = if remotes.lines().any(|l| l.trim() == req.remote_name.trim()) {
                    "set-url"
                } else {
                    "add"
                };
                run_git(
                    &clone_dir,
                    &["remote", action, req.remote_name.trim(), req.remote_url.as_str()],
                    &log_tx,
                    None,
                )?;
            }
            (Some(tmp), clone_dir)
        }
        PatchTarget::LocalProject => {
            let Some(local) = req.local_dir.clone() else {
                bail!("No local project loaded");
            };
            if !is_git_repo(&local) {
                bail!("Loaded local folder is not a git repository");
            }
            if !req.dry_run && !req.local_only_no_push && !branch.is_empty() && current_branch(&local).as_deref() != Some(branch) {
                let head_ref = format!("refs/heads/{branch}");
                if succeeds(&local, &["show-ref", "--verify", "-q", &head_ref]) {
                    run_git(&local, &["checkout", branch], &log_tx, None)?;
                } else {
                    run_git(&local, &["checkout", "-b", branch], &log_tx, None)?;
                }
            }
            (None, local)
        }
    };

    // Dry run: run `git apply --check` for every patch without touching working tree or remote.
    if req.dry_run {
        for patch_path in &req.patch_paths {
            let patch_str = patch_path.to_string_lossy().to_string();
            let mut args = vec!["apply", "--check", "--stat", strip_flag.as_str()];
            if req.three_way {
                args.push("--3way");
            }
            if req.ignore_whitespace {
                args.push("--ignore-whitespace");
            }
            if req.reverse {
                args.push("--reverse");
            }
            args.push(&patch_str);
            run_git(&work_dir, &args, &log_tx, None)?;
        }
        return Ok(format!(
            "Patch check passed: {} patch file(s) apply cleanly against {branch}. Nothing changed.",
            req.patch_paths.len()
        ));
    }

    let identity = build_identity_args(&work_dir, &req.author_name, &req.author_email, &req.account);

    match req.method {
        PatchApplyMethod::GitAm => {
            if req.reverse {
                bail!("Reverse (-R) is only supported with 'git apply + commit'");
            }
            if req.local_only_no_push {
                log_tx(LogEntry::new(
                    LogLevel::Info,
                    "Applying mailbox patch(es) with git am...",
                ));
            }
            for patch_path in &req.patch_paths {
                let patch_str = patch_path.to_string_lossy().to_string();
                let mut args: Vec<&str> = identity.iter().flat_map(|v| ["-c", v.as_str()]).collect();
                args.push("am");
                args.push(strip_flag.as_str());
                if req.three_way {
                    args.push("--3way");
                }
                if req.ignore_whitespace {
                    args.push("--ignore-whitespace");
                }
                args.push(&patch_str);
                if let Err(e) = run_git(&work_dir, &args, &log_tx, None) {
                    // Clean up broken am state before returning.
                    let _ = run_git(&work_dir, &["am", "--abort"], &log_tx, None);
                    return Err(e);
                }
            }
            if req.local_only_no_push {
                return Ok(format!(
                    "Applied {} patch file(s) via git am locally.",
                    req.patch_paths.len()
                ));
            }
        }
        PatchApplyMethod::ApplyAndCommit => {
            for patch_path in &req.patch_paths {
                let patch_str = patch_path.to_string_lossy().to_string();
                let mut args = vec!["apply", strip_flag.as_str()];
                if req.three_way {
                    args.push("--3way");
                }
                if req.ignore_whitespace {
                    args.push("--ignore-whitespace");
                }
                if req.reverse {
                    args.push("--reverse");
                }
                args.push(&patch_str);
                run_git(&work_dir, &args, &log_tx, None)?;
            }

            if req.local_only_no_push {
                return Ok(format!(
                    "Applied {} patch file(s) to local working tree (not committed).",
                    req.patch_paths.len()
                ));
            }

            run_git(&work_dir, &["add", "-A"], &log_tx, None)?;
            let nothing_staged = succeeds(&work_dir, &["diff", "--cached", "--quiet"]);
            if !nothing_staged || req.amend {
                let mut args: Vec<&str> = identity.iter().flat_map(|v| ["-c", v.as_str()]).collect();
                args.push("commit");
                if req.amend {
                    args.push("--amend");
                }
                let msg = if req.commit_message.trim().is_empty() {
                    "fix: apply patch"
                } else {
                    req.commit_message.trim()
                };
                args.extend(["-m", msg]);
                if !req.commit_description.trim().is_empty() {
                    args.extend(["-m", req.commit_description.trim()]);
                }
                run_git(&work_dir, &args, &log_tx, None)?;
            } else {
                bail!("Patch produced no changes to commit");
            }
        }
    }

    let tag = req.tag_name.as_deref();
    if let Some(tag) = tag {
        run_git(&work_dir, &["tag", "-f", tag], &log_tx, None)?;
    }

    if req.target == PatchTarget::LocalProject {
        let remotes = run_git(&work_dir, &["remote"], &log_tx, None)?;
        let action = if remotes.lines().any(|l| l.trim() == req.remote_name.trim()) {
            "set-url"
        } else {
            "add"
        };
        run_git(
            &work_dir,
            &["remote", action, req.remote_name.trim(), req.remote_url.as_str()],
            &log_tx,
            None,
        )?;
    }

    let mut args = vec!["push", "-u"];
    match req.push_mode {
        PushMode::ForceWithLease => args.push("--force-with-lease"),
        PushMode::ForcePush => args.push("--force"),
        _ => {}
    }
    args.extend([req.remote_name.trim(), branch]);
    run_git(&work_dir, &args, &log_tx, tok)?;

    if let Some(tag) = tag {
        run_git(
            &work_dir,
            &["push", req.remote_name.trim(), &format!("refs/tags/{tag}")],
            &log_tx,
            tok,
        )?;
    }

    Ok(format!(
        "Applied {} patch file(s) and pushed to {}/{branch}",
        req.patch_paths.len(),
        req.remote_name.trim()
    ))
}

fn parse_upstream_track(track: &str) -> (usize, usize) {
    let trimmed = track.trim();
    let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return (0, 0);
    };
    let mut ahead = 0usize;
    let mut behind = 0usize;
    for part in inner.split(',') {
        let part = part.trim();
        if let Some(n) = part.strip_prefix("ahead ") {
            if let Ok(val) = n.trim().parse::<usize>() {
                ahead = val;
            }
        } else if let Some(n) = part.strip_prefix("behind ") {
            if let Ok(val) = n.trim().parse::<usize>() {
                behind = val;
            }
        }
    }
    (ahead, behind)
}

pub fn list_branches_detailed(dir: &Path) -> Vec<BranchInfo> {
    if !is_git_repo(dir) {
        return Vec::new();
    }
    let Ok(output) = git(dir)
        .args([
            "for-each-ref",
            "--format=%(HEAD)%x1f%(refname:short)%x1f%(upstream:short)%x1f%(upstream:track)",
            "refs/heads",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let mut branches = Vec::new();
    for line in raw.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.split('\x1f');
        let (Some(head), Some(name)) = (fields.next(), fields.next()) else {
            continue;
        };
        let upstream_raw = fields.next().unwrap_or("").trim();
        let track_raw = fields.next().unwrap_or("").trim();
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let (ahead, behind) = parse_upstream_track(track_raw);
        branches.push(BranchInfo {
            name: name.to_string(),
            is_current: head.trim() == "*",
            is_remote: false,
            upstream: if upstream_raw.is_empty() {
                None
            } else {
                Some(upstream_raw.to_string())
            },
            ahead,
            behind,
        });
    }
    branches
}

pub fn create_branch(
    dir: &Path,
    name: &str,
    checkout: bool,
    log_tx: impl Fn(LogEntry),
) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let name = name.trim();
    if name.is_empty() {
        bail!("Branch name cannot be empty");
    }
    if checkout {
        run_git(dir, &["checkout", "-b", name], &log_tx, None)?;
        Ok(format!("Created and switched to {name}"))
    } else {
        run_git(dir, &["branch", name], &log_tx, None)?;
        Ok(format!("Created branch {name}"))
    }
}

pub fn switch_branch(dir: &Path, name: &str, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let name = name.trim();
    if name.is_empty() {
        bail!("Branch name cannot be empty");
    }
    run_git(dir, &["checkout", name], &log_tx, None)?;
    Ok(format!("Switched to {name}"))
}

pub fn rename_branch(
    dir: &Path,
    old_name: &str,
    new_name: &str,
    log_tx: impl Fn(LogEntry),
) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let old_name = old_name.trim();
    let new_name = new_name.trim();
    if old_name.is_empty() || new_name.is_empty() {
        bail!("Branch names cannot be empty");
    }
    run_git(dir, &["branch", "-m", old_name, new_name], &log_tx, None)?;
    Ok(format!("Renamed {old_name} to {new_name}"))
}

pub fn delete_branch(
    dir: &Path,
    name: &str,
    force: bool,
    log_tx: impl Fn(LogEntry),
) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let name = name.trim();
    if name.is_empty() {
        bail!("Branch name cannot be empty");
    }
    let flag = if force { "-D" } else { "-d" };
    run_git(dir, &["branch", flag, name], &log_tx, None)?;
    Ok(format!("Deleted branch {name}"))
}

pub fn list_stashes(dir: &Path) -> Vec<String> {
    if !is_git_repo(dir) {
        return Vec::new();
    }
    let Ok(output) = git(dir)
        .args(["stash", "list", "--pretty=format:%gd  %s"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

pub fn apply_stash_ref(
    dir: &Path,
    stash_ref: &str,
    pop: bool,
    log_tx: impl Fn(LogEntry),
) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let stash_ref = stash_ref.trim();
    if stash_ref.is_empty() {
        bail!("Stash reference cannot be empty");
    }
    let verb = if pop { "pop" } else { "apply" };
    run_git(dir, &["stash", verb, stash_ref], &log_tx, None)?;
    Ok(if pop {
        format!("Popped {stash_ref}")
    } else {
        format!("Applied {stash_ref}")
    })
}

pub fn drop_stash_ref(dir: &Path, stash_ref: &str, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let stash_ref = stash_ref.trim();
    if stash_ref.is_empty() {
        bail!("Stash reference cannot be empty");
    }
    run_git(dir, &["stash", "drop", stash_ref], &log_tx, None)?;
    Ok(format!("Dropped {stash_ref}"))
}

pub fn cherry_pick_commit(dir: &Path, sha: &str, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let sha = sha.trim();
    if sha.is_empty() {
        bail!("Commit SHA cannot be empty");
    }
    run_git(dir, &["cherry-pick", sha], &log_tx, None)?;
    Ok(format!("Cherry-picked {sha}"))
}

pub fn revert_commit(dir: &Path, sha: &str, log_tx: impl Fn(LogEntry)) -> Result<String> {
    if !is_git_repo(dir) {
        bail!("Not a git repository");
    }
    let sha = sha.trim();
    if sha.is_empty() {
        bail!("Commit SHA cannot be empty");
    }
    run_git(dir, &["revert", "--no-edit", sha], &log_tx, None)?;
    Ok(format!("Reverted {sha}"))
}

pub fn append_gitignore_entry(dir: &Path, pattern: &str) -> Result<()> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        bail!("Ignore pattern cannot be empty");
    }
    let path = dir.join(".gitignore");
    let existing = fs::read_to_string(&path).unwrap_or_default();
    if existing.lines().any(|line| line.trim() == pattern) {
        return Ok(());
    }
    let mut updated = existing;
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(pattern);
    updated.push('\n');
    fs::write(&path, updated).context("Failed to update .gitignore")
}

fn split_git_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                } else {
                    current.push(c);
                }
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    in_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                        in_token = true;
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        args.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                }
                _ => {
                    current.push(c);
                    in_token = true;
                }
            },
        }
    }
    if in_token {
        args.push(current);
    }
    args
}

pub fn run_custom_git_command(
    dir: &Path,
    raw_command: &str,
    token: Option<&str>,
) -> (String, String, bool) {
    let trimmed = raw_command.trim();
    let stripped = trimmed.strip_prefix("git ").unwrap_or(trimmed).trim();
    let args = split_git_args(stripped);
    if args.is_empty() {
        return (String::new(), "Empty git command".to_string(), false);
    }
    let mut cmd = git(dir);
    if let Some(tok) = token.filter(|t| !t.is_empty()) {
        cmd.args([
            "-c",
            "credential.helper=",
            "-c",
            "credential.https://github.com.helper=!f() { echo username=x-access-token; echo \"password=$GP_TOKEN\"; }; f",
        ])
        .env("GP_TOKEN", tok);
    }
    match cmd.args(&args).output() {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            (stdout, stderr, output.status.success())
        }
        Err(err) => (String::new(), format!("Git not found in PATH: {err}"), false),
    }
}
