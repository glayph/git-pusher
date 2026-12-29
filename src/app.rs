use crate::core::patch::{self, ParsedPatch, PatchApplyMethod, PatchTarget};
use crate::core::{config, git_engine, github_api, scanner};
use crate::models::{
    AccountProfile, AppConfig, CenterTab, CommitDetail, CommitEntry, FileEntry, FileFilter,
    LogEntry, LogLevel, PushMode, PushProfile, RepoInfo, WorkerEvent,
};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use tempfile::TempDir;

pub struct GitPushApp {
    pub(crate) cfg: AppConfig,
    pub(crate) active_account_id: Option<String>,
    pub(crate) active_token: Option<String>,
    pub(crate) token_input: String,
    pub(crate) token_status: String,
    pub(crate) settings_open: bool,
    pub(crate) console_open: bool,
    pub(crate) busy: bool,

    // Project state
    pub(crate) _temp_dir: Option<TempDir>,
    pub(crate) project_dir: Option<PathBuf>,
    pub(crate) project_label: String,
    pub(crate) files: Vec<FileEntry>,
    pub(crate) selected_file_idx: Option<usize>,
    pub(crate) file_search: String,
    pub(crate) file_filter: FileFilter,
    pub(crate) preview_text: String,
    pub(crate) diff_text: String,
    pub(crate) commits: Vec<CommitEntry>,
    pub(crate) selected_commit_idx: Option<usize>,
    pub(crate) commit_detail: Option<CommitDetail>,
    pub(crate) commit_detail_loading: bool,

    // Patch state
    pub(crate) loaded_patches: Vec<ParsedPatch>,
    pub(crate) selected_patch_idx: Option<usize>,
    pub(crate) patch_apply_method: PatchApplyMethod,
    pub(crate) patch_target: PatchTarget,
    pub(crate) patch_strip_level: u8,
    pub(crate) patch_three_way: bool,
    pub(crate) patch_ignore_ws: bool,
    pub(crate) patch_reverse: bool,

    // GitHub state
    pub(crate) repos: Vec<RepoInfo>,
    pub(crate) repo_search: String,
    pub(crate) selected_repo: Option<usize>,
    pub(crate) branches: Vec<String>,
    pub(crate) last_url: Option<String>,

    // Navigation & Push panel
    pub(crate) active_tab: CenterTab,
    pub(crate) remote_name: String,
    pub(crate) target_branch: String,
    pub(crate) push_mode: PushMode,
    pub(crate) commit_message: String,
    pub(crate) commit_description: String,
    pub(crate) amend: bool,
    pub(crate) optional_tag: String,

    // Admin / PR / Release fields
    pub(crate) new_repo_name: String,
    pub(crate) new_repo_desc: String,
    pub(crate) new_repo_private: bool,
    pub(crate) pr_title: String,
    pub(crate) pr_base: String,
    pub(crate) pr_body: String,
    pub(crate) rel_tag: String,
    pub(crate) rel_name: String,
    pub(crate) rel_notes: String,

    // Logs & worker channel
    pub(crate) logs: Vec<LogEntry>,
    pub(crate) tx: Sender<WorkerEvent>,
    pub(crate) rx: Receiver<WorkerEvent>,
}

impl GitPushApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let cfg = config::load_config();
        let (tx, rx) = mpsc::channel();
        let logs = vec![LogEntry::new(LogLevel::Info, "Ready")];

        let mut active_account_id = None;
        let mut active_token = None;
        let mut token_status = String::new();
        let initial_acc_id = cfg
            .default_account_id
            .clone()
            .or_else(|| cfg.accounts.first().map(|a| a.id.clone()));
        if let Some(acc_id) = initial_acc_id.as_deref() {
            if let Ok(tok) = config::load_token(acc_id) {
                let uname = cfg
                    .accounts
                    .iter()
                    .find(|a| a.id == acc_id)
                    .map(|a| format!("@{}", a.username))
                    .unwrap_or_else(|| "Keychain loaded".to_string());
                token_status = uname;
                active_account_id = Some(acc_id.to_string());
                active_token = Some(tok.clone());
                let tx_clone = tx.clone();
                thread::spawn(move || {
                    let _ = tx_clone.send(match github_api::list_repos(&tok) {
                        Ok(repos) => WorkerEvent::ReposLoaded(repos),
                        Err(e) => WorkerEvent::TokenError(e.to_string()),
                    });
                });
            }
        }

        let default_branch = cfg.default_branch.clone();
        Self {
            cfg,
            active_account_id,
            active_token,
            token_input: String::new(),
            token_status,
            settings_open: false,
            console_open: false,
            busy: false,
            _temp_dir: None,
            project_dir: None,
            project_label: "—".to_string(),
            files: Vec::new(),
            selected_file_idx: None,
            file_search: String::new(),
            file_filter: FileFilter::All,
            preview_text: String::new(),
            diff_text: String::new(),
            commits: Vec::new(),
            selected_commit_idx: None,
            commit_detail: None,
            commit_detail_loading: false,
            loaded_patches: Vec::new(),
            selected_patch_idx: None,
            patch_apply_method: PatchApplyMethod::ApplyAndCommit,
            patch_target: PatchTarget::RemoteClone,
            patch_strip_level: 1,
            patch_three_way: true,
            patch_ignore_ws: false,
            patch_reverse: false,
            repos: Vec::new(),
            repo_search: String::new(),
            selected_repo: None,
            branches: vec![default_branch.clone()],
            last_url: None,
            active_tab: CenterTab::Preview,
            remote_name: "origin".to_string(),
            target_branch: default_branch.clone(),
            push_mode: PushMode::DirectPush,
            commit_message: String::new(),
            commit_description: String::new(),
            amend: false,
            optional_tag: String::new(),
            new_repo_name: String::new(),
            new_repo_desc: String::new(),
            new_repo_private: true,
            pr_title: String::new(),
            pr_base: default_branch,
            pr_body: String::new(),
            rel_tag: String::new(),
            rel_name: String::new(),
            rel_notes: String::new(),
            logs,
            tx,
            rx,
        }
    }

    pub(crate) fn log(&mut self, level: LogLevel, msg: impl Into<String>) {
        self.logs.push(LogEntry::new(level, msg));
    }

    pub(crate) fn load_dropped_path(&mut self, path: PathBuf) {
        if patch::is_patch_path(&path) {
            self.load_patch_files(vec![path]);
            return;
        }
        if path.is_dir() {
            self._temp_dir = None;
            self.project_label = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "folder".to_string());
            self.project_dir = Some(path);
            self.rescan_project();
            if self.active_tab == CenterTab::Patch && self.loaded_patches.is_empty() {
                self.active_tab = CenterTab::Preview;
            }
        } else if path.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("zip")) == Some(true) {
            match scanner::extract_zip(&path, self.cfg.flatten_zip_root) {
                Ok((tmp, root)) => {
                    self._temp_dir = Some(tmp);
                    self.project_label = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "archive.zip".to_string());
                    self.project_dir = Some(root);
                    self.rescan_project();
                }
                Err(e) => self.log(LogLevel::Error, format!("ZIP error: {e}")),
            }
        } else if path.is_file() {
            match scanner::stage_individual_files(&[path]) {
                Ok((tmp, root)) => {
                    self._temp_dir = Some(tmp);
                    self.project_label = "1 file".to_string();
                    self.project_dir = Some(root);
                    self.rescan_project();
                }
                Err(e) => self.log(LogLevel::Error, format!("File error: {e}")),
            }
        }
    }

    pub(crate) fn load_patch_files(&mut self, paths: Vec<PathBuf>) {
        let mut parsed = Vec::new();
        for p in paths {
            match patch::parse_patch_file(&p, self.cfg.scan_secrets_before_push) {
                Ok(entry) => parsed.push(entry),
                Err(e) => self.log(LogLevel::Error, format!("Patch error: {e:#}")),
            }
        }
        if parsed.is_empty() {
            return;
        }

        let first = &parsed[0];
        let detected_mbox = parsed.iter().any(|p| p.is_mbox);
        if self.commit_message.trim().is_empty() {
            self.commit_message = first.suggested_commit_message();
        }
        if self.commit_description.trim().is_empty() {
            if let Some(desc) = &first.description {
                self.commit_description = desc.clone();
            }
        }
        self.patch_apply_method = if detected_mbox {
            PatchApplyMethod::GitAm
        } else {
            PatchApplyMethod::ApplyAndCommit
        };
        if self.project_dir.as_ref().is_some_and(|d| git_engine::is_git_repo(d)) {
            self.patch_target = PatchTarget::LocalProject;
        } else {
            self.patch_target = PatchTarget::RemoteClone;
        }

        let count = parsed.len();
        let warn_count = parsed.iter().filter(|p| p.secret_warning.is_some()).count();
        self.loaded_patches = parsed;
        self.selected_patch_idx = Some(0);
        self.active_tab = CenterTab::Patch;

        if warn_count > 0 {
            self.log(
                LogLevel::Warning,
                format!("Loaded {count} patch file(s) ({warn_count} with secret warning)"),
            );
        } else {
            self.log(LogLevel::Success, format!("Loaded {count} patch file(s)"));
        }
    }

    pub(crate) fn clear_patches(&mut self) {
        self.loaded_patches.clear();
        self.selected_patch_idx = None;
        if self.active_tab == CenterTab::Patch {
            self.active_tab = CenterTab::Preview;
        }
    }

    pub(crate) fn export_diff_patch(&mut self) {
        let Some(dir) = self.project_dir.clone() else {
            self.log(LogLevel::Warning, "No project loaded");
            return;
        };
        let diff = git_engine::read_full_diff(&dir);
        if diff.trim().is_empty() {
            self.log(LogLevel::Warning, "No uncommitted diff to export");
            return;
        }
        let default_name = format!("{}.patch", self.project_label.replace(' ', "-"));
        if let Some(dest) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("Patch", &["patch", "diff"])
            .save_file()
        {
            match std::fs::write(&dest, diff) {
                Ok(()) => self.log(LogLevel::Success, format!("Exported patch to {}", dest.display())),
                Err(e) => self.log(LogLevel::Error, format!("Export failed: {e}")),
            }
        }
    }

    pub(crate) fn suggest_commit_message(&mut self) {
        if self.active_tab == CenterTab::Patch && !self.loaded_patches.is_empty() {
            let idx = self.selected_patch_idx.unwrap_or(0);
            if let Some(p) = self.loaded_patches.get(idx) {
                self.commit_message = p.suggested_commit_message();
                if self.commit_description.trim().is_empty() {
                    if let Some(desc) = &p.description {
                        self.commit_description = desc.clone();
                    }
                }
                return;
            }
        }
        self.commit_message = git_engine::suggest_commit_message_for_files(&self.files);
    }

    pub(crate) fn apply_commit_prefix(&mut self, prefix: &str) {
        let msg = self.commit_message.trim().to_string();
        let stripped = msg
            .split_once(": ")
            .map(|(head, rest)| {
                let h = head.split('(').next().unwrap_or(head);
                if matches!(h, "feat" | "fix" | "chore" | "refactor" | "docs" | "test" | "style") {
                    rest
                } else {
                    msg.as_str()
                }
            })
            .unwrap_or(msg.as_str());
        self.commit_message = format!("{prefix}: {stripped}");
    }

    pub(crate) fn rescan_project(&mut self) {
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        let ignore = self
            .cfg
            .profiles
            .get(self.cfg.active_profile_index)
            .map(|p| p.ignore_patterns.clone())
            .unwrap_or_default();
        let statuses = git_engine::read_status(&dir);
        self.files = scanner::scan_directory(&dir, &ignore, &statuses, self.cfg.scan_secrets_before_push);
        // ZIP / file uploads are partial copies: files missing from them are not deletions.
        if self._temp_dir.is_some() {
            self.files.retain(|f| f.status != crate::models::FileStatus::Deleted);
        }
        self.selected_file_idx = if self.files.is_empty() { None } else { Some(0) };
        if let Some(branch) = git_engine::current_branch(&dir) {
            self.target_branch = branch;
        }
        self.diff_text.clear();
        self.commits.clear();
        self.selected_commit_idx = None;
        self.commit_detail = None;
        self.commit_detail_loading = false;
        self.update_selected_file_views();
        self.refresh_history();
    }

    pub(crate) fn refresh_history(&self) {
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let commits = git_engine::read_commits(&dir, 50);
            let _ = tx.send(WorkerEvent::CommitsLoaded(commits));
        });
    }

    pub(crate) fn select_commit(&mut self, idx: usize) {
        let Some(commit) = self.commits.get(idx) else {
            return;
        };
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        self.selected_commit_idx = Some(idx);
        let sha = commit.full_sha.clone();
        self.commit_detail = None;
        self.commit_detail_loading = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let detail = git_engine::read_commit_detail(&dir, &sha);
            let _ = tx.send(WorkerEvent::CommitDetailLoaded(detail));
        });
    }

    pub(crate) fn export_commit_as_patch(&mut self, sha: &str, short_sha: &str) {
        let Some(dir) = self.project_dir.clone() else {
            self.log(LogLevel::Warning, "No project loaded");
            return;
        };
        match git_engine::export_commit_patch(&dir, sha) {
            Ok(patch_text) => {
                let default_name = format!("{short_sha}.patch");
                if let Some(dest) = rfd::FileDialog::new()
                    .set_file_name(&default_name)
                    .add_filter("Patch", &["patch", "diff"])
                    .save_file()
                {
                    match std::fs::write(&dest, patch_text) {
                        Ok(()) => self.log(
                            LogLevel::Success,
                            format!("Exported commit {short_sha} to {}", dest.display()),
                        ),
                        Err(e) => self.log(LogLevel::Error, format!("Export failed: {e}")),
                    }
                }
            }
            Err(e) => self.log(LogLevel::Error, format!("{e:#}")),
        }
    }

    pub(crate) fn load_commit_into_patch_tab(&mut self, sha: &str, short_sha: &str) {
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        match git_engine::export_commit_patch(&dir, sha) {
            Ok(patch_text) => {
                let tmp_path = std::env::temp_dir().join(format!("gitpush-{short_sha}.patch"));
                if let Err(e) = std::fs::write(&tmp_path, &patch_text) {
                    self.log(LogLevel::Error, format!("Temp patch write failed: {e}"));
                    return;
                }
                let size_bytes = patch_text.len() as u64;
                let parsed = patch::parse_patch_text(
                    format!("{short_sha}.patch"),
                    tmp_path,
                    size_bytes,
                    patch_text,
                    self.cfg.scan_secrets_before_push,
                );
                self.commit_message = parsed.suggested_commit_message();
                if let Some(desc) = &parsed.description {
                    self.commit_description = desc.clone();
                }
                self.patch_apply_method = PatchApplyMethod::GitAm;
                self.loaded_patches = vec![parsed];
                self.selected_patch_idx = Some(0);
                self.active_tab = CenterTab::Patch;
                self.log(LogLevel::Success, format!("Loaded commit {short_sha} into Patch tab"));
            }
            Err(e) => self.log(LogLevel::Error, format!("{e:#}")),
        }
    }

    pub(crate) fn update_selected_file_views(&mut self) {
        let Some(idx) = self.selected_file_idx else {
            self.preview_text.clear();
            self.diff_text.clear();
            return;
        };
        let Some(file) = self.files.get(idx) else {
            return;
        };
        self.preview_text = scanner::read_preview(&file.abs_path, 64 * 1024);
        if let Some(dir) = &self.project_dir {
            let rel = file.rel_path.clone();
            let dir_clone = dir.clone();
            let tx = self.tx.clone();
            thread::spawn(move || {
                let diff = git_engine::read_file_diff(&dir_clone, &rel);
                let _ = tx.send(WorkerEvent::DiffLoaded { path: rel, content: diff });
            });
        }
    }

    pub(crate) fn poll_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                WorkerEvent::Log(entry) => self.logs.push(entry),
                WorkerEvent::TokenVerified {
                    username,
                    scopes,
                    repos,
                } => {
                    self.busy = false;
                    let acc_id = format!("github-{username}");
                    if let Some(tok) = self.active_token.clone() {
                        if let Err(e) = config::store_token(&acc_id, &tok) {
                            self.log(LogLevel::Warning, format!("Token not saved for next start: {e:#}"));
                        }
                    }
                    let profile = AccountProfile {
                        id: acc_id.clone(),
                        label: username.clone(),
                        username: username.clone(),
                        scopes,
                    };
                    if let Some(existing) = self.cfg.accounts.iter_mut().find(|a| a.id == acc_id) {
                        *existing = profile;
                    } else {
                        self.cfg.accounts.push(profile);
                    }
                    self.cfg.default_account_id = Some(acc_id.clone());
                    self.active_account_id = Some(acc_id);
                    let _ = config::save_config(&self.cfg);
                    self.token_status = format!("@{username}");
                    self.repos = repos;
                    self.selected_repo = None;
                    self.branches = vec![self.cfg.default_branch.clone()];
                    self.token_input.clear();
                    self.log(LogLevel::Success, format!("Connected @{username}"));
                }
                WorkerEvent::TokenError(err) => {
                    self.busy = false;
                    self.token_status = format!("Error: {err}");
                    self.console_open = true;
                    self.log(LogLevel::Error, err);
                }
                WorkerEvent::ReposLoaded(repos) => {
                    self.busy = false;
                    let chosen = self.selected_repo().map(|r| r.full_name.clone());
                    self.repos = repos;
                    self.selected_repo = chosen.and_then(|n| self.repos.iter().position(|r| r.full_name == n));
                }
                WorkerEvent::RepoCreated(repo) => {
                    self.busy = false;
                    self.last_url = Some(repo.html_url.clone());
                    self.log(LogLevel::Success, format!("Created {}", repo.full_name));
                    self.repos.insert(0, repo);
                    self.selected_repo = Some(0);
                    self.new_repo_name.clear();
                    self.new_repo_desc.clear();
                }
                WorkerEvent::BranchesLoaded(branches) => {
                    self.branches = branches;
                }
                WorkerEvent::DiffLoaded { path, content } => {
                    let current = self.selected_file_idx.and_then(|i| self.files.get(i));
                    if current.is_some_and(|f| f.rel_path == path) {
                        self.diff_text = content;
                    }
                }
                WorkerEvent::CommitsLoaded(commits) => {
                    let prev_sha = self
                        .selected_commit_idx
                        .and_then(|i| self.commits.get(i))
                        .map(|c| c.full_sha.clone());
                    self.commits = commits;
                    if let Some(sha) = prev_sha {
                        if let Some(new_idx) = self.commits.iter().position(|c| c.full_sha == sha) {
                            self.selected_commit_idx = Some(new_idx);
                        } else if !self.commits.is_empty() {
                            self.select_commit(0);
                        } else {
                            self.selected_commit_idx = None;
                            self.commit_detail = None;
                        }
                    } else if !self.commits.is_empty() {
                        self.select_commit(0);
                    } else {
                        self.selected_commit_idx = None;
                        self.commit_detail = None;
                    }
                }
                WorkerEvent::CommitDetailLoaded(detail) => {
                    let current_sha = self
                        .selected_commit_idx
                        .and_then(|i| self.commits.get(i))
                        .map(|c| c.full_sha.as_str());
                    if current_sha == Some(detail.full_sha.as_str()) {
                        self.commit_detail = Some(detail);
                        self.commit_detail_loading = false;
                    }
                }
                WorkerEvent::SyncCompleted(msg) => {
                    self.busy = false;
                    self.log(LogLevel::Success, msg);
                    self.rescan_project();
                }
                WorkerEvent::PushCompleted { summary } => {
                    self.busy = false;
                    self.console_open = true;
                    self.log(LogLevel::Success, summary);
                    self.rescan_project();
                }
                WorkerEvent::PushFailed(err) => {
                    self.busy = false;
                    self.console_open = true;
                    self.log(LogLevel::Error, err);
                }
                WorkerEvent::PrCreated(url) => {
                    self.busy = false;
                    self.last_url = Some(url.clone());
                    self.log(LogLevel::Success, format!("PR: {url}"));
                }
                WorkerEvent::ReleaseCreated(url) => {
                    self.busy = false;
                    self.last_url = Some(url.clone());
                    self.log(LogLevel::Success, format!("Release: {url}"));
                }
            }
        }
    }

    pub(crate) fn run_sync_op(&mut self, op: &'static str) {
        let Some(dir) = self.project_dir.clone() else {
            self.log(LogLevel::Warning, "No project loaded");
            return;
        };
        let remote = self.remote_name.clone();
        let branch = self.target_branch.clone();
        let token = self.active_token.clone().unwrap_or_default();
        self.busy = true;
        self.console_open = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let log_tx = |e| {
                let _ = tx.send(WorkerEvent::Log(e));
            };
            let res = match op {
                "fetch" => git_engine::fetch_all(&dir, &token, log_tx),
                "pull" => git_engine::pull_rebase(&dir, &remote, &branch, &token, log_tx),
                "stash" => git_engine::stash_push(&dir, log_tx),
                "pop" => git_engine::stash_pop(&dir, log_tx),
                _ => Ok("Done".to_string()),
            };
            match res {
                Ok(msg) => {
                    let _ = tx.send(WorkerEvent::SyncCompleted(msg));
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::PushFailed(e.to_string()));
                }
            }
        });
    }

    pub(crate) fn trigger_patch_push(&mut self, dry_run: bool, local_only_no_push: bool) {
        if self.loaded_patches.is_empty() {
            self.log(LogLevel::Warning, "Load a .patch or .diff file first");
            return;
        }

        let target = if local_only_no_push {
            PatchTarget::LocalProject
        } else {
            self.patch_target
        };

        let (repo_url, default_branch, repo_full, token) = if local_only_no_push {
            (
                String::new(),
                self.target_branch.trim().to_string(),
                String::new(),
                self.active_token.clone().unwrap_or_default(),
            )
        } else {
            let Some(repo) = self.selected_repo().cloned() else {
                self.log(LogLevel::Warning, "Select a repository");
                return;
            };
            let Some(tok) = self.active_token.clone() else {
                self.settings_open = true;
                return;
            };
            if self.push_mode == PushMode::NewBranchWithPr && self.target_branch.trim() == repo.default_branch {
                self.console_open = true;
                self.log(LogLevel::Warning, "Branch + PR: type a new branch name first");
                return;
            }
            (repo.clone_url, repo.default_branch, repo.full_name, tok)
        };

        let tag_name = if self.optional_tag.trim().is_empty() {
            None
        } else {
            Some(self.optional_tag.trim().to_string())
        };
        let account = self
            .active_account()
            .map(|a| a.username.clone())
            .unwrap_or_default();

        let req = git_engine::PatchApplyRequest {
            patch_paths: self.loaded_patches.iter().map(|p| p.file_path.clone()).collect(),
            target,
            local_dir: self.project_dir.clone(),
            remote_name: self.remote_name.trim().to_string(),
            remote_url: repo_url,
            default_branch: default_branch.clone(),
            target_branch: self.target_branch.trim().to_string(),
            push_mode: self.push_mode.clone(),
            method: self.patch_apply_method,
            strip_level: self.patch_strip_level,
            three_way: self.patch_three_way,
            ignore_whitespace: self.patch_ignore_ws,
            reverse: self.patch_reverse,
            commit_message: self.commit_message.trim().to_string(),
            commit_description: self.commit_description.clone(),
            amend: self.amend,
            dry_run,
            local_only_no_push,
            author_name: self.cfg.default_author_name.clone(),
            author_email: self.cfg.default_author_email.clone(),
            tag_name,
            token: token.clone(),
            account,
        };

        let auto_pr = !dry_run && !local_only_no_push && self.push_mode == PushMode::NewBranchWithPr;
        let pr_title = if self.commit_message.trim().is_empty() {
            self.loaded_patches[0].suggested_commit_message()
        } else {
            self.commit_message.trim().to_string()
        };
        let pr_head = self.target_branch.trim().to_string();
        let pr_base = default_branch;

        self.busy = true;
        self.console_open = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let log_tx = |entry| {
                let _ = tx.send(WorkerEvent::Log(entry));
            };
            match git_engine::execute_patch_push(&req, log_tx) {
                Ok(summary) => {
                    if auto_pr && pr_head != pr_base && !repo_full.is_empty() {
                        match github_api::create_pull_request(
                            &token,
                            &repo_full,
                            &pr_title,
                            &pr_head,
                            &pr_base,
                            "",
                        ) {
                            Ok(url) => {
                                let _ = tx.send(WorkerEvent::PrCreated(url));
                            }
                            Err(e) => {
                                let _ = tx.send(WorkerEvent::Log(LogEntry::new(
                                    LogLevel::Warning,
                                    format!("PR error: {e}"),
                                )));
                            }
                        }
                    }
                    let _ = tx.send(WorkerEvent::PushCompleted { summary });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::PushFailed(e.to_string()));
                }
            }
        });
    }

    pub(crate) fn trigger_push(&mut self, dry_run: bool) {
        let Some(project_dir) = self.project_dir.clone() else {
            self.log(LogLevel::Warning, "Load folder or ZIP first");
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)).cloned() else {
            self.log(LogLevel::Warning, "Select a repository");
            return;
        };
        let Some(token) = self.active_token.clone() else {
            self.settings_open = true;
            return;
        };

        let selected_files: Vec<String> = self
            .files
            .iter()
            .filter(|f| f.selected)
            .map(|f| f.rel_path.clone())
            .collect();

        let tag_name = if self.optional_tag.trim().is_empty() {
            None
        } else {
            Some(self.optional_tag.trim().to_string())
        };

        if self.push_mode == PushMode::NewBranchWithPr && self.target_branch.trim() == repo.default_branch {
            self.console_open = true;
            self.log(LogLevel::Warning, "Branch + PR: type a new branch name first");
            return;
        }
        let account = self.active_account().map(|a| a.username.clone()).unwrap_or_default();

        let req = git_engine::PushRequest {
            account,
            project_dir,
            remote_name: self.remote_name.trim().to_string(),
            remote_url: repo.clone_url.clone(),
            target_branch: self.target_branch.trim().to_string(),
            push_mode: self.push_mode.clone(),
            commit_message: self.commit_message.trim().to_string(),
            commit_description: self.commit_description.clone(),
            amend: self.amend,
            dry_run,
            author_name: self.cfg.default_author_name.clone(),
            author_email: self.cfg.default_author_email.clone(),
            selected_files,
            tag_name,
            token: token.clone(),
        };

        let auto_pr = !dry_run && self.push_mode == PushMode::NewBranchWithPr;
        let pr_title = self.commit_message.trim().to_string();
        let pr_head = self.target_branch.trim().to_string();
        let pr_base = repo.default_branch.clone();
        let repo_full = repo.full_name.clone();

        self.busy = true;
        self.console_open = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let log_tx = |entry| {
                let _ = tx.send(WorkerEvent::Log(entry));
            };
            match git_engine::execute_push(&req, log_tx) {
                Ok(summary) => {
                    if auto_pr && pr_head != pr_base {
                        match github_api::create_pull_request(
                            &token,
                            &repo_full,
                            &pr_title,
                            &pr_head,
                            &pr_base,
                            "",
                        ) {
                            Ok(url) => {
                                let _ = tx.send(WorkerEvent::PrCreated(url));
                            }
                            Err(e) => {
                                let _ = tx.send(WorkerEvent::Log(LogEntry::new(
                                    LogLevel::Warning,
                                    format!("PR error: {e}"),
                                )));
                            }
                        }
                    }
                    let _ = tx.send(WorkerEvent::PushCompleted { summary });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::PushFailed(e.to_string()));
                }
            }
        });
    }

    pub(crate) fn selected_repo(&self) -> Option<&RepoInfo> {
        self.selected_repo.and_then(|i| self.repos.get(i))
    }

    pub(crate) fn open_files(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let (patches, others): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.into_iter().partition(|p| patch::is_patch_path(p));

        if !patches.is_empty() {
            self.load_patch_files(patches);
        }
        if others.len() == 1 {
            self.load_dropped_path(others[0].clone());
        } else if !others.is_empty() {
            match scanner::stage_individual_files(&others) {
                Ok((tmp, root)) => {
                    self._temp_dir = Some(tmp);
                    self.project_label = format!("{} files", others.len());
                    self.project_dir = Some(root);
                    self.rescan_project();
                }
                Err(e) => self.log(LogLevel::Error, format!("File error: {e}")),
            }
        }
    }

    /// Run a GitHub API call in the background.
    pub(crate) fn spawn_api(
        &mut self,
        job: impl FnOnce(&str) -> anyhow::Result<WorkerEvent> + Send + 'static,
    ) {
        let Some(token) = self.active_token.clone() else {
            self.settings_open = true;
            return;
        };
        self.busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let event = job(&token).unwrap_or_else(|e| WorkerEvent::PushFailed(format!("{e:#}")));
            let _ = tx.send(event);
        });
    }

    pub(crate) fn connect(&mut self) {
        let token = self.token_input.trim().to_string();
        self.active_token = Some(token.clone());
        self.busy = true;
        self.token_status = "Verifying...".to_string();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = github_api::verify_token(&token).and_then(|(username, scopes)| {
                let repos = github_api::list_repos(&token)?;
                Ok(WorkerEvent::TokenVerified { username, scopes, repos })
            });
            let _ = tx.send(result.unwrap_or_else(|e| WorkerEvent::TokenError(format!("{e:#}"))));
        });
    }

    pub(crate) fn active_account(&self) -> Option<&AccountProfile> {
        let id = self.active_account_id.as_deref()?;
        self.cfg.accounts.iter().find(|a| a.id == id)
    }

    pub(crate) fn switch_account(&mut self, account_id: &str) {
        match config::load_token(account_id) {
            Ok(tok) => {
                let uname = self
                    .cfg
                    .accounts
                    .iter()
                    .find(|a| a.id == account_id)
                    .map(|a| a.username.clone())
                    .unwrap_or_else(|| account_id.to_string());
                self.active_account_id = Some(account_id.to_string());
                self.cfg.default_account_id = Some(account_id.to_string());
                self.active_token = Some(tok.clone());
                self.token_status = format!("@{uname}");
                self.repos.clear();
                self.selected_repo = None;
                self.branches = vec![self.cfg.default_branch.clone()];
                self.busy = true;
                let _ = config::save_config(&self.cfg);
                let tx = self.tx.clone();
                thread::spawn(move || {
                    let _ = tx.send(match github_api::list_repos(&tok) {
                        Ok(repos) => WorkerEvent::ReposLoaded(repos),
                        Err(e) => WorkerEvent::TokenError(e.to_string()),
                    });
                });
                self.log(LogLevel::Success, format!("Switched to @{uname}"));
            }
            Err(e) => {
                self.token_status = format!("Keychain error: {e}");
                self.log(LogLevel::Error, format!("Could not load token for {account_id}: {e:#}"));
            }
        }
    }

    pub(crate) fn remove_account(&mut self, account_id: &str) {
        let _ = config::delete_token(account_id);
        let removed_label = self
            .cfg
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| format!("@{}", a.username))
            .unwrap_or_else(|| account_id.to_string());
        self.cfg.accounts.retain(|a| a.id != account_id);

        if self.active_account_id.as_deref() == Some(account_id) {
            if let Some(next_id) = self.cfg.accounts.first().map(|a| a.id.clone()) {
                self.switch_account(&next_id);
            } else {
                self.active_account_id = None;
                self.cfg.default_account_id = None;
                self.active_token = None;
                self.repos.clear();
                self.selected_repo = None;
                self.token_status = "Disconnected".to_string();
                let _ = config::save_config(&self.cfg);
            }
        } else {
            if self.cfg.default_account_id.as_deref() == Some(account_id) {
                self.cfg.default_account_id = self.active_account_id.clone();
            }
            let _ = config::save_config(&self.cfg);
        }
        self.log(LogLevel::Info, format!("Removed account {removed_label}"));
    }

    pub(crate) fn disconnect(&mut self) {
        if let Some(id) = self.active_account_id.clone() {
            self.remove_account(&id);
        } else if let Some(id) = self.cfg.default_account_id.clone() {
            self.remove_account(&id);
        }
    }

    pub(crate) fn save(&mut self) {
        match config::save_config(&self.cfg) {
            Ok(()) => self.log(LogLevel::Success, "Saved"),
            Err(e) => self.log(LogLevel::Error, format!("Save failed: {e:#}")),
        }
    }

    pub(crate) fn save_profile(&mut self) {
        let name = self.target_branch.trim().to_string();
        let mut profile = PushProfile {
            name: name.clone(),
            remote: self.remote_name.trim().to_string(),
            target_branch: name.clone(),
            push_mode: self.push_mode.clone(),
            ..PushProfile::default()
        };
        let index = match self.cfg.profiles.iter().position(|p| p.name == name) {
            Some(i) => {
                profile.ignore_patterns = self.cfg.profiles[i].ignore_patterns.clone();
                self.cfg.profiles[i] = profile;
                i
            }
            None => {
                self.cfg.profiles.push(profile);
                self.cfg.profiles.len() - 1
            }
        };
        self.cfg.active_profile_index = index;
        self.save();
    }
}
