use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum PushMode {
    DirectPush,
    NewBranchWithPr,
    ForceWithLease,
    ForcePush,
}

impl PushMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::DirectPush => "Direct",
            Self::NewBranchWithPr => "Branch + PR",
            Self::ForceWithLease => "Force (lease)",
            Self::ForcePush => "Force",
        }
    }
}

impl Default for PushMode {
    fn default() -> Self {
        Self::DirectPush
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFilter {
    All,
    Changed,
    Selected,
    Warnings,
}

impl FileFilter {
    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Changed => "Changed",
            Self::Selected => "Selected",
            Self::Warnings => "Warnings",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountProfile {
    pub id: String,
    pub label: String,
    pub username: String,
    pub scopes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushProfile {
    pub name: String,
    pub remote: String,
    pub target_branch: String,
    pub push_mode: PushMode,
    pub auto_create_pr: bool,
    pub create_tag: bool,
    pub ignore_patterns: Vec<String>,
}

impl Default for PushProfile {
    fn default() -> Self {
        Self {
            name: "main".to_string(),
            remote: "origin".to_string(),
            target_branch: "main".to_string(),
            push_mode: PushMode::DirectPush,
            auto_create_pr: false,
            create_tag: false,
            ignore_patterns: vec![
                ".env".to_string(),
                "node_modules/".to_string(),
                "target/".to_string(),
                "dist/".to_string(),
                ".DS_Store".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub version: u32,
    pub default_account_id: Option<String>,
    pub accounts: Vec<AccountProfile>,
    pub default_author_name: String,
    pub default_author_email: String,
    pub default_branch: String,
    pub flatten_zip_root: bool,
    pub scan_secrets_before_push: bool,
    pub active_profile_index: usize,
    pub profiles: Vec<PushProfile>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: 2,
            default_account_id: None,
            accounts: Vec::new(),
            default_author_name: String::new(),
            default_author_email: String::new(),
            default_branch: "main".to_string(),
            flatten_zip_root: true,
            scan_secrets_before_push: true,
            active_profile_index: 0,
            profiles: vec![PushProfile::default()],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Untracked,
    Ignored,
    Unchanged,
}

impl FileStatus {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::Added => "A",
            Self::Modified => "M",
            Self::Deleted => "D",
            Self::Untracked => "U",
            Self::Ignored => "I",
            Self::Unchanged => " ",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub size_bytes: u64,
    pub status: FileStatus,
    pub selected: bool,
    pub secret_warning: Option<String>,
    pub large_file_warning: bool,
}

#[derive(Debug, Clone)]
pub struct CommitEntry {
    pub full_sha: String,
    pub short_sha: String,
    pub author: String,
    pub email: String,
    pub date: String,
    pub subject: String,
}

#[derive(Debug, Clone)]
pub struct CommitDetail {
    pub full_sha: String,
    pub body: String,
    pub files: Vec<(String, String)>, // (status badge e.g. M/A/D, path)
    pub diff: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct RepoInfo {
    pub name: String,
    pub full_name: String,
    pub default_branch: String,
    pub private: bool,
    pub clone_url: String,
    pub html_url: String,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Command,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: DateTime<Local>,
    pub level: LogLevel,
    pub message: String,
}

impl LogEntry {
    pub fn new(level: LogLevel, message: impl Into<String>) -> Self {
        Self {
            timestamp: Local::now(),
            level,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CenterTab {
    Preview,
    Diff,
    Patch,
    History,
    Release,
    NewRepo,
}

#[derive(Debug)]
pub enum WorkerEvent {
    Log(LogEntry),
    TokenVerified {
        username: String,
        scopes: Vec<String>,
        repos: Vec<RepoInfo>,
    },
    TokenError(String),
    ReposLoaded(Vec<RepoInfo>),
    RepoCreated(RepoInfo),
    BranchesLoaded(Vec<String>),
    DiffLoaded {
        path: String,
        content: String,
    },
    CommitsLoaded(Vec<CommitEntry>),
    CommitDetailLoaded(CommitDetail),
    SyncCompleted(String),
    PushCompleted {
        summary: String,
    },
    PushFailed(String),
    PrCreated(String),
    ReleaseCreated(String),
}
