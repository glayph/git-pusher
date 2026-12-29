use anyhow::{Context, Result};
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchApplyMethod {
    /// Apply diff onto the branch and create a single commit (`git apply` + `git commit`).
    ApplyAndCommit,
    /// Apply mailbox/format-patch preserving author, date, and multi-commit messages (`git am`).
    GitAm,
}

impl PatchApplyMethod {
    pub fn label(&self) -> &'static str {
        match self {
            Self::ApplyAndCommit => "git apply + commit",
            Self::GitAm => "git am (preserve commits)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchTarget {
    /// Shallow-clone the selected GitHub repo into a temp directory, apply, and push.
    RemoteClone,
    /// Apply onto the currently loaded local project directory.
    LocalProject,
}

impl PatchTarget {
    pub fn label(&self) -> &'static str {
        match self {
            Self::RemoteClone => "Remote repo (temp clone)",
            Self::LocalProject => "Loaded local project",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchChangeType {
    Added,
    Modified,
    Deleted,
    Renamed,
}

impl PatchChangeType {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::Added => "A",
            Self::Modified => "M",
            Self::Deleted => "D",
            Self::Renamed => "R",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PatchFileStat {
    pub path: String,
    pub change_type: PatchChangeType,
    pub additions: usize,
    pub deletions: usize,
}

#[derive(Debug, Clone)]
pub struct ParsedPatch {
    pub file_name: String,
    pub file_path: PathBuf,
    pub size_bytes: u64,
    pub raw_content: String,
    pub subject: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub is_mbox: bool,
    pub commit_count: usize,
    pub files: Vec<PatchFileStat>,
    pub total_additions: usize,
    pub total_deletions: usize,
    pub secret_warning: Option<String>,
}

/// Returns true if the path has a `.patch` or `.diff` extension (case-insensitive).
pub fn is_patch_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("patch") || ext.eq_ignore_ascii_case("diff"))
        .unwrap_or(false)
}

/// Read and parse a `.patch` or `.diff` file from disk.
pub fn parse_patch_file(path: &Path, scan_secrets: bool) -> Result<ParsedPatch> {
    let raw_content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read patch file: {}", path.display()))?;
    let size_bytes = raw_content.len() as u64;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "patch.diff".to_string());

    Ok(parse_patch_text(
        file_name,
        path.to_path_buf(),
        size_bytes,
        raw_content,
        scan_secrets,
    ))
}

/// Parse raw unified diff or `git format-patch` mbox text into structured metadata.
pub fn parse_patch_text(
    file_name: String,
    file_path: PathBuf,
    size_bytes: u64,
    raw_content: String,
    scan_secrets: bool,
) -> ParsedPatch {
    let mut subject: Option<String> = None;
    let mut author: Option<String> = None;
    let mut description_lines: Vec<String> = Vec::new();
    let mut commit_count: usize = 0;

    // Detect git format-patch / mbox headers.
    let mut in_header = false;
    let mut in_body = false;
    let mut seen_first_patch = false;

    for line in raw_content.lines() {
        if line.starts_with("From ") && line.contains(" 00:00:00 ") || line.starts_with("From ") && line.len() > 45 && line.as_bytes().get(5).is_some_and(|b| b.is_ascii_hexdigit()) {
            commit_count += 1;
            if !seen_first_patch {
                in_header = true;
                in_body = false;
            }
            continue;
        }
        if !seen_first_patch && in_header {
            if let Some(val) = line.strip_prefix("From: ") {
                if author.is_none() {
                    author = Some(val.trim().to_string());
                }
            } else if let Some(val) = line.strip_prefix("Subject: ") {
                if subject.is_none() {
                    subject = Some(clean_patch_subject(val.trim()));
                }
            } else if line.trim().is_empty() {
                in_header = false;
                in_body = true;
            }
            continue;
        }
        if !seen_first_patch && in_body {
            if line == "---" || line.starts_with("diff --git ") {
                in_body = false;
                seen_first_patch = true;
            } else {
                description_lines.push(line.to_string());
            }
        }
    }

    let is_mbox = commit_count > 0 || (subject.is_some() && raw_content.contains("\n---\n"));
    if commit_count == 0 {
        commit_count = 1;
    }

    let description = {
        let joined = description_lines.join("\n").trim().to_string();
        if joined.is_empty() {
            None
        } else {
            Some(joined)
        }
    };

    let files = parse_file_stats(&raw_content);
    let total_additions = files.iter().map(|f| f.additions).sum();
    let total_deletions = files.iter().map(|f| f.deletions).sum();
    let secret_warning = if scan_secrets {
        detect_secret_in_patch(&raw_content)
    } else {
        None
    };

    ParsedPatch {
        file_name,
        file_path,
        size_bytes,
        raw_content,
        subject,
        author,
        description,
        is_mbox,
        commit_count,
        files,
        total_additions,
        total_deletions,
        secret_warning,
    }
}

fn clean_patch_subject(raw: &str) -> String {
    let mut s = raw.trim();
    if s.starts_with('[') {
        if let Some(end) = s.find(']') {
            let prefix = &s[1..end];
            if prefix.to_ascii_uppercase().contains("PATCH") {
                s = s[end + 1..].trim();
            }
        }
    }
    s.to_string()
}

fn strip_diff_prefix(path: &str) -> String {
    let trimmed = path.trim();
    if let Some(rest) = trimmed.strip_prefix("a/").or_else(|| trimmed.strip_prefix("b/")) {
        rest.to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_file_stats(raw: &str) -> Vec<PatchFileStat> {
    let mut files: Vec<PatchFileStat> = Vec::new();
    let mut current: Option<PatchFileStat> = None;
    let mut in_hunk = false;

    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(done) = current.take() {
                files.push(done);
            }
            let path = rest
                .split_whitespace()
                .nth(1)
                .map(strip_diff_prefix)
                .unwrap_or_else(|| rest.trim().to_string());
            current = Some(PatchFileStat {
                path,
                change_type: PatchChangeType::Modified,
                additions: 0,
                deletions: 0,
            });
            in_hunk = false;
            continue;
        }

        if let Some(ref mut cur) = current {
            if !in_hunk {
                if line.starts_with("new file mode") {
                    cur.change_type = PatchChangeType::Added;
                } else if line.starts_with("deleted file mode") {
                    cur.change_type = PatchChangeType::Deleted;
                } else if line.starts_with("rename from ") {
                    cur.change_type = PatchChangeType::Renamed;
                } else if let Some(to) = line.strip_prefix("rename to ") {
                    cur.path = to.trim().to_string();
                    cur.change_type = PatchChangeType::Renamed;
                } else if let Some(new_p) = line.strip_prefix("+++ ") {
                    let clean = strip_diff_prefix(new_p);
                    if clean != "/dev/null" {
                        cur.path = clean;
                    }
                } else if line.starts_with("@@ ") {
                    in_hunk = true;
                }
            } else if line.starts_with("@@ ") {
                in_hunk = true;
            } else if line.starts_with('+') && !line.starts_with("+++ ") {
                cur.additions += 1;
            } else if line.starts_with('-') && !line.starts_with("--- ") {
                cur.deletions += 1;
            } else if line.starts_with("From ") || line == "-- " {
                in_hunk = false;
            }
        } else if let Some(new_p) = line.strip_prefix("+++ ") {
            // Plain unified diff without `diff --git` header.
            let clean = strip_diff_prefix(new_p);
            if clean != "/dev/null" {
                current = Some(PatchFileStat {
                    path: clean,
                    change_type: PatchChangeType::Modified,
                    additions: 0,
                    deletions: 0,
                });
                in_hunk = false;
            }
        }
    }

    if let Some(done) = current.take() {
        files.push(done);
    }

    // Deduplicate if the same file was touched by multiple commits in an mbox patch.
    let mut merged: Vec<PatchFileStat> = Vec::new();
    for stat in files {
        if let Some(existing) = merged.iter_mut().find(|f| f.path == stat.path) {
            existing.additions += stat.additions;
            existing.deletions += stat.deletions;
        } else {
            merged.push(stat);
        }
    }
    merged
}

fn detect_secret_in_patch(raw: &str) -> Option<String> {
    let re = Regex::new(
        r"(ghp_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[0-9A-Z]{16}|-----BEGIN (RSA|OPENSSH|EC|PRIVATE) KEY-----)",
    )
    .ok()?;

    for line in raw.lines() {
        if line.starts_with('+') && !line.starts_with("+++ ") && re.is_match(&line[1..]) {
            return Some("Possible secret/token pattern detected in added patch line".to_string());
        }
    }
    None
}

impl ParsedPatch {
    pub fn suggested_commit_message(&self) -> String {
        if let Some(ref subj) = self.subject {
            if !subj.trim().is_empty() {
                return subj.trim().to_string();
            }
        }
        let stem = Path::new(&self.file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("patch")
            .replace(['-', '_'], " ");
        format!("fix: apply {stem}")
    }
}

#[derive(Debug, Clone)]
pub struct PatchConflict {
    pub file: String,
    pub line: Option<usize>,
    pub message: String,
}

/// Parse `git apply` / `git am` stderr lines into structured conflict diagnostics.
pub fn parse_apply_conflicts(stderr: &str) -> Vec<PatchConflict> {
    let mut conflicts = Vec::new();

    for raw_line in stderr.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some(rest) = line.strip_prefix("error: patch failed: ") {
            let (file, line_no) = match rest.rsplit_once(':') {
                Some((path, num)) => match num.trim().parse::<usize>() {
                    Ok(n) => (path.trim().to_string(), Some(n)),
                    Err(_) => (rest.trim().to_string(), None),
                },
                None => (rest.trim().to_string(), None),
            };
            conflicts.push(PatchConflict {
                file,
                line: line_no,
                message: line.to_string(),
            });
        } else if let Some(rest) = line
            .strip_prefix("error: ")
            .and_then(|s| s.strip_suffix(": patch does not apply"))
        {
            conflicts.push(PatchConflict {
                file: rest.trim().to_string(),
                line: None,
                message: line.to_string(),
            });
        } else if line.starts_with("CONFLICT (") {
            if let Some((_, file_part)) = line.rsplit_once(" in ") {
                conflicts.push(PatchConflict {
                    file: file_part.trim().to_string(),
                    line: None,
                    message: line.to_string(),
                });
            }
        }
    }

    conflicts
}

/// Persist pasted patch text to a temp file and parse it into a `ParsedPatch`.
pub fn parse_pasted_patch(raw_text: &str, label: &str, scan_secrets: bool) -> Result<ParsedPatch> {
    if raw_text.trim().is_empty() {
        anyhow::bail!("Pasted patch text is empty");
    }

    let ts = chrono::Local::now().timestamp_millis();
    let temp_name = format!("gitpush-paste-{ts}.patch");
    let temp_path = std::env::temp_dir().join(&temp_name);

    fs::write(&temp_path, raw_text)
        .with_context(|| format!("Failed to write temp patch file: {}", temp_path.display()))?;

    let size_bytes = raw_text.len() as u64;
    let file_name = if label.trim().is_empty() {
        temp_name
    } else {
        label.trim().to_string()
    };

    Ok(parse_patch_text(
        file_name,
        temp_path,
        size_bytes,
        raw_text.to_string(),
        scan_secrets,
    ))
}

/// Swap a patch up (`delta = -1`) or down (`delta = +1`) in the queue, returning its new index.
pub fn move_patch(patches: &mut Vec<ParsedPatch>, idx: usize, delta: isize) -> Option<usize> {
    if idx >= patches.len() || delta == 0 {
        return None;
    }

    let target = if delta < 0 {
        idx.checked_sub(delta.unsigned_abs())?
    } else {
        idx.checked_add(delta as usize)?
    };

    if target >= patches.len() {
        return None;
    }

    patches.swap(idx, target);
    Some(target)
}

/// Split a unified diff into `(header_summary, hunk_text)` pairs at each `@@ ` line.
pub fn extract_hunks(raw_patch: &str) -> Vec<(String, String)> {
    let mut hunks: Vec<(String, String)> = Vec::new();
    let mut current_file: Option<String> = None;
    let mut current_header: Option<String> = None;
    let mut current_lines: Vec<&str> = Vec::new();
    let mut in_hunk = false;

    for line in raw_patch.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(header) = current_header.take() {
                hunks.push((header, current_lines.join("\n")));
                current_lines.clear();
            }
            let path = rest
                .split_whitespace()
                .nth(1)
                .map(strip_diff_prefix)
                .unwrap_or_else(|| rest.trim().to_string());
            current_file = Some(path);
            in_hunk = false;
            continue;
        }

        if !in_hunk {
            if let Some(new_p) = line.strip_prefix("+++ ") {
                let clean = strip_diff_prefix(new_p);
                if clean != "/dev/null" {
                    current_file = Some(clean);
                }
                continue;
            }
        }

        if line.starts_with("@@ ") {
            if let Some(header) = current_header.take() {
                hunks.push((header, current_lines.join("\n")));
                current_lines.clear();
            }
            let summary = match current_file.as_deref() {
                Some(file) => format!("{file}: {line}"),
                None => line.to_string(),
            };
            current_header = Some(summary);
            current_lines.push(line);
            in_hunk = true;
            continue;
        }

        if in_hunk {
            if line.starts_with("From ") || line == "-- " {
                if let Some(header) = current_header.take() {
                    hunks.push((header, current_lines.join("\n")));
                    current_lines.clear();
                }
                in_hunk = false;
            } else {
                current_lines.push(line);
            }
        }
    }

    if let Some(header) = current_header.take() {
        hunks.push((header, current_lines.join("\n")));
    }

    hunks
}

