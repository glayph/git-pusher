use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

const IGNORED_DIRS: &[&str] = &[".git", "target", "node_modules"];

/// Lightweight snapshot of a workspace directory mapping relative paths
/// to `(size_bytes, mtime_secs)` for fast polling-based change detection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirSnapshot {
    pub entries: HashMap<String, (u64, u64)>,
}

impl DirSnapshot {
    /// Capture a snapshot of all files under `root`, skipping `.git`, `target`,
    /// and `node_modules` directories for speed.
    pub fn capture(root: &Path) -> Self {
        let mut entries = HashMap::new();

        if !root.is_dir() {
            return Self { entries };
        }

        for entry in WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 {
                    return true;
                }
                let name = e.file_name().to_string_lossy();
                !IGNORED_DIRS.contains(&name.as_ref())
            })
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }

            let Ok(rel) = entry.path().strip_prefix(root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");

            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let size_bytes = meta.len();
            let mtime_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);

            entries.insert(rel_str, (size_bytes, mtime_secs));
        }

        Self { entries }
    }

    /// Return `true` if any file was added, removed, resized, or modified
    /// compared to `other`.
    pub fn has_changes(&self, other: &Self) -> bool {
        self.entries != other.entries
    }
}

/// Resolve a relative path inside `root`, rejecting empty paths, null bytes,
/// absolute paths, drive/root prefixes, and parent directory (`..`) traversal.
fn resolve_safe_path(root: &Path, rel_path: &str) -> Result<PathBuf> {
    if rel_path.trim().is_empty() {
        bail!("Path cannot be empty");
    }
    if rel_path.contains('\0') {
        bail!("Path contains null byte");
    }

    let candidate = Path::new(rel_path);
    if candidate.is_absolute() {
        bail!("Absolute paths are not allowed: {}", rel_path);
    }

    let mut clean_rel = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::Normal(part) => clean_rel.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                bail!("Parent directory traversal ('..') is not allowed: {}", rel_path);
            }
            Component::RootDir | Component::Prefix(_) => {
                bail!("Absolute or prefixed paths are not allowed: {}", rel_path);
            }
        }
    }

    if clean_rel.as_os_str().is_empty() {
        bail!("Path cannot resolve to the workspace root: {}", rel_path);
    }

    Ok(root.join(clean_rel))
}

/// Create a new file at `rel_path` inside `root` with `initial_content`.
/// Fails if the file already exists. Parent directories are created as needed.
pub fn create_file(root: &Path, rel_path: &str, initial_content: &str) -> Result<PathBuf> {
    let target = resolve_safe_path(root, rel_path)?;
    if target.exists() {
        bail!("File already exists: {}", rel_path);
    }

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create parent directory for {}", rel_path))?;
    }

    fs::write(&target, initial_content)
        .with_context(|| format!("Failed to create file: {}", rel_path))?;
    Ok(target)
}

/// Create a directory (and any missing parent directories) at `rel_path` inside `root`.
pub fn create_dir(root: &Path, rel_path: &str) -> Result<PathBuf> {
    let target = resolve_safe_path(root, rel_path)?;
    fs::create_dir_all(&target)
        .with_context(|| format!("Failed to create directory: {}", rel_path))?;
    Ok(target)
}

/// Write `content` to `rel_path` inside `root`, creating parent directories if needed.
pub fn save_file(root: &Path, rel_path: &str, content: &str) -> Result<()> {
    let target = resolve_safe_path(root, rel_path)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create parent directory for {}", rel_path))?;
    }

    fs::write(&target, content).with_context(|| format!("Failed to save file: {}", rel_path))?;
    Ok(())
}

/// Rename or move a file or directory within `root`.
pub fn rename_path(root: &Path, old_rel: &str, new_rel: &str) -> Result<PathBuf> {
    let old_path = resolve_safe_path(root, old_rel)?;
    let new_path = resolve_safe_path(root, new_rel)?;

    if !old_path.exists() {
        bail!("Source path does not exist: {}", old_rel);
    }
    if old_path != new_path && new_path.exists() {
        bail!("Destination path already exists: {}", new_rel);
    }

    if let Some(parent) = new_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create parent directory for {}", new_rel))?;
    }

    fs::rename(&old_path, &new_path)
        .with_context(|| format!("Failed to rename {} to {}", old_rel, new_rel))?;
    Ok(new_path)
}

/// Delete a file or directory (recursively) at `rel_path` inside `root`.
pub fn delete_path(root: &Path, rel_path: &str) -> Result<()> {
    let target = resolve_safe_path(root, rel_path)?;
    if !target.exists() {
        bail!("Path does not exist: {}", rel_path);
    }

    if target.is_dir() {
        fs::remove_dir_all(&target)
            .with_context(|| format!("Failed to delete directory: {}", rel_path))?;
    } else {
        fs::remove_file(&target)
            .with_context(|| format!("Failed to delete file: {}", rel_path))?;
    }

    Ok(())
}

/// Duplicate a file at `rel_path` inside `root`, creating `<stem>-copy.<ext>`
/// (or `<stem>-copy` if there is no extension). If that name already exists,
/// appends a numeric suffix (`-2`, `-3`, ...).
pub fn duplicate_file(root: &Path, rel_path: &str) -> Result<PathBuf> {
    let src = resolve_safe_path(root, rel_path)?;
    if !src.is_file() {
        bail!("Source is not a file: {}", rel_path);
    }

    let parent = src
        .parent()
        .context("Unable to determine parent directory for file")?;
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .context("Invalid UTF-8 file stem")?;
    let ext = src.extension().and_then(|e| e.to_str());

    let build_name = |suffix: Option<usize>| -> String {
        let copy_part = match suffix {
            None => format!("{}-copy", stem),
            Some(n) => format!("{}-copy-{}", stem, n),
        };
        match ext {
            Some(e) => format!("{}.{}", copy_part, e),
            None => copy_part,
        }
    };

    let mut dst = parent.join(build_name(None));
    let mut counter = 2usize;
    while dst.exists() {
        dst = parent.join(build_name(Some(counter)));
        counter += 1;
    }

    fs::copy(&src, &dst)
        .with_context(|| format!("Failed to duplicate file: {}", rel_path))?;
    Ok(dst)
}
