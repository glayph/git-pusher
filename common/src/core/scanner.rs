use crate::models::{FileEntry, FileStatus};
use anyhow::{Context, Result};
use regex::Regex;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use walkdir::WalkDir;
use zip::ZipArchive;

const LARGE_FILE_THRESHOLD: u64 = 100 * 1024 * 1024; // 100 MB (GitHub hard limit)
const MAX_SCAN_BYTES: usize = 256 * 1024; // 256 KB head scan for secret detection

/// Extract a `.zip` archive into a managed temporary directory.
/// If `flatten_single_root` is true and the archive wraps everything in one folder,
/// the returned project root points directly inside that folder.
pub fn extract_zip(zip_path: &Path, flatten_single_root: bool) -> Result<(TempDir, PathBuf)> {
    let file = File::open(zip_path)
        .with_context(|| format!("Failed to open archive: {}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).context("Invalid or corrupted ZIP archive")?;
    let temp_dir = TempDir::new().context("Failed to create temporary extraction directory")?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue; // Skip unsafe zip-slip entries
        };
        let out_path = temp_dir.path().join(rel_path);

        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = File::create(&out_path)?;
            io::copy(&mut entry, &mut out_file)?;
            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&out_path, fs::Permissions::from_mode((mode & 0o777) | 0o600))?;
            }
        }
    }

    let mut project_root = temp_dir.path().to_path_buf();
    if flatten_single_root {
        let children: Vec<PathBuf> = fs::read_dir(&project_root)?
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.file_name().and_then(|n| n.to_str()) != Some("__MACOSX"))
            .collect();
        if children.len() == 1 && children[0].is_dir() {
            project_root = children[0].clone();
        }
    }

    Ok((temp_dir, project_root))
}

/// Copy individually selected files into a clean temporary project folder.
pub fn stage_individual_files(files: &[PathBuf]) -> Result<(TempDir, PathBuf)> {
    let temp_dir = TempDir::new().context("Failed to create temporary project directory")?;
    let root = temp_dir.path().to_path_buf();

    for src in files {
        if src.is_file() {
            if let Some(name) = src.file_name() {
                fs::copy(src, root.join(name))?;
            }
        }
    }

    Ok((temp_dir, root))
}

/// Scan a project directory, apply ignore patterns, detect secrets & large files,
/// and merge optional Git status codes.
pub fn scan_directory(
    root: &Path,
    ignore_patterns: &[String],
    git_statuses: &HashMap<String, FileStatus>,
    scan_secrets: bool,
) -> Vec<FileEntry> {
    let secret_regex = if scan_secrets {
        Regex::new(
            r"(ghp_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[0-9A-Z]{16}|-----BEGIN (RSA|OPENSSH|EC|PRIVATE) KEY-----)",
        )
        .ok()
    } else {
        None
    };

    let mut entries = Vec::new();
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git"
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let abs_path = entry.path().to_path_buf();
        let Ok(rel) = abs_path.strip_prefix(root) else {
            continue;
        };
        let rel_path = rel.to_string_lossy().replace('\\', "/");
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);

        let is_ignored = matches_ignore(&rel_path, ignore_patterns);
        let status = if is_ignored {
            FileStatus::Ignored
        } else {
            git_statuses
                .get(&rel_path)
                .copied()
                .unwrap_or(if root.join(".git").exists() {
                    // .gitignore'd directories are reported as "dir/".
                    if git_statuses.iter().any(|(p, s)| {
                        *s == FileStatus::Ignored && p.ends_with('/') && rel_path.starts_with(p.as_str())
                    }) {
                        FileStatus::Ignored
                    } else {
                        FileStatus::Unchanged
                    }
                } else {
                    FileStatus::Untracked
                })
        };

        let secret_warning = if scan_secrets && !is_ignored {
            detect_secret(&rel_path, &abs_path, secret_regex.as_ref())
        } else {
            None
        };

        let large_file_warning = size_bytes >= LARGE_FILE_THRESHOLD;
        let selected = status != FileStatus::Ignored && secret_warning.is_none() && !large_file_warning;

        entries.push(FileEntry {
            rel_path,
            abs_path,
            size_bytes,
            status,
            selected,
            secret_warning,
            large_file_warning,
        });
    }

    // Deleted files are not on disk, but the deletion must be pushable.
    for (rel_path, status) in git_statuses {
        if *status == FileStatus::Deleted && !root.join(rel_path).exists() {
            entries.push(FileEntry {
                rel_path: rel_path.clone(),
                abs_path: root.join(rel_path),
                size_bytes: 0,
                status: *status,
                selected: true,
                secret_warning: None,
                large_file_warning: false,
            });
        }
    }

    entries.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    entries
}

fn matches_ignore(rel_path: &str, patterns: &[String]) -> bool {
    let lower = rel_path.to_lowercase();
    for pat in patterns {
        let p = pat.trim().to_lowercase();
        if p.is_empty() {
            continue;
        }
        if p.ends_with('/') {
            let dir = p.trim_end_matches('/');
            if lower.starts_with(&p) || lower.contains(&format!("/{dir}/")) {
                return true;
            }
        } else if lower == p || lower.ends_with(&format!("/{p}")) {
            return true;
        }
    }
    false
}

fn detect_secret(rel_path: &str, abs_path: &Path, re: Option<&Regex>) -> Option<String> {
    let file_name = Path::new(rel_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();

    if file_name == ".env" || (file_name.starts_with(".env.") && !file_name.ends_with(".example") && !file_name.ends_with(".sample")) || file_name.ends_with(".pem") || file_name == "id_rsa" {
        return Some("Sensitive filename (.env / key)".to_string());
    }

    let regex = re?;
    let mut file = File::open(abs_path).ok()?;
    let mut buf = vec![0u8; MAX_SCAN_BYTES];
    let n = file.read(&mut buf).ok()?;
    buf.truncate(n);
    let text = String::from_utf8_lossy(&buf);

    if regex.is_match(&text) {
        return Some("Possible secret/token pattern detected".to_string());
    }
    None
}

pub fn read_preview(path: &Path, max_bytes: usize) -> String {
    let Ok(mut file) = File::open(path) else {
        return "Unable to open file for preview.".to_string();
    };
    let mut buf = vec![0u8; max_bytes];
    let Ok(n) = file.read(&mut buf) else {
        return "Unable to read file.".to_string();
    };
    buf.truncate(n);

    if buf.contains(&0) {
        return "[Binary file — preview unavailable]".to_string();
    }
    String::from_utf8_lossy(&buf).into_owned()
}
