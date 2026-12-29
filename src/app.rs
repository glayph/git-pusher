use crate::core::patch::{self, ParsedPatch, PatchApplyMethod, PatchConflict, PatchTarget};
use crate::core::{config, git_engine, github_api, scanner, watcher};
use crate::models::{
    AccountProfile, AppConfig, BranchInfo, CenterTab, CommitDetail, CommitEntry, EditorTab,
    FileEntry, FileFilter, LogEntry, LogLevel, PushMode, PushProfile, RemoteTreeEntry, RepoInfo,
    RepoSettings, ThemeMode, WorkerEvent, WorkflowRunInfo,
};
use crate::ui::editor::{EditorAction, EditorUiState};
use crate::ui::explorer::{ExplorerAction, ExplorerState};
use crate::ui::repo_control::{RepoControlAction, RepoControlState};
use crate::ui::terminal::{PaletteAction, TerminalState};
use std::time::{Duration, Instant};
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

    // IDE Editor, Tree Explorer, Repo Control, Terminal & Watcher
    pub(crate) editor_tabs: Vec<EditorTab>,
    pub(crate) active_editor_idx: Option<usize>,
    pub(crate) editor_ui: EditorUiState,
    pub(crate) explorer_state: ExplorerState,
    pub(crate) remote_tree: Vec<RemoteTreeEntry>,
    pub(crate) repo_control_state: RepoControlState,
    pub(crate) local_branches: Vec<BranchInfo>,
    pub(crate) stashes: Vec<String>,
    pub(crate) workflow_runs: Vec<WorkflowRunInfo>,
    pub(crate) terminal_state: TerminalState,
    pub(crate) patch_conflicts: Vec<PatchConflict>,
    pub(crate) last_snapshot: Option<watcher::DirSnapshot>,
    pub(crate) last_watch_poll: Instant,
    pub(crate) applied_theme: Option<ThemeMode>,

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
            editor_tabs: Vec::new(),
            active_editor_idx: None,
            editor_ui: EditorUiState::default(),
            explorer_state: ExplorerState::default(),
            remote_tree: Vec::new(),
            repo_control_state: RepoControlState::default(),
            local_branches: Vec::new(),
            stashes: Vec::new(),
            workflow_runs: Vec::new(),
            terminal_state: TerminalState::default(),
            patch_conflicts: Vec::new(),
            last_snapshot: None,
            last_watch_poll: Instant::now(),
            applied_theme: None,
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
            let recent = path.to_string_lossy().to_string();
            config::push_recent(&mut self.cfg.recent_projects, recent, 10);
            let _ = config::save_config(&self.cfg);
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
        self.patch_conflicts.clear();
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
        self.refresh_local_branches();
        if let Some(dir) = &self.project_dir {
            self.last_snapshot = Some(watcher::DirSnapshot::capture(dir));
        }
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
                    let conflicts = patch::parse_apply_conflicts(&err);
                    if !conflicts.is_empty() {
                        self.patch_conflicts = conflicts;
                    }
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
                WorkerEvent::RemoteTreeLoaded(entries) => {
                    self.busy = false;
                    self.remote_tree = entries;
                    self.log(
                        LogLevel::Info,
                        format!("Loaded {} remote item(s)", self.remote_tree.len()),
                    );
                }
                WorkerEvent::RemoteFileLoaded { path, content, sha } => {
                    self.busy = false;
                    let title = std::path::Path::new(&path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.clone());
                    let id = format!("remote:{path}");
                    if let Some(pos) = self.editor_tabs.iter().position(|t| t.id == id) {
                        self.editor_tabs[pos].content = content.clone();
                        self.editor_tabs[pos].saved_content = content;
                        self.editor_tabs[pos].remote_sha = Some(sha);
                        self.active_editor_idx = Some(pos);
                    } else {
                        self.editor_tabs.push(EditorTab {
                            id,
                            title,
                            path: path.clone(),
                            is_remote: true,
                            remote_sha: Some(sha),
                            content: content.clone(),
                            saved_content: content,
                        });
                        self.active_editor_idx = Some(self.editor_tabs.len() - 1);
                    }
                    self.active_tab = CenterTab::Editor;
                    self.editor_ui.status_hint = format!("Opened remote {path}");
                }
                WorkerEvent::RemoteFileSaved { path, sha, message } => {
                    self.busy = false;
                    let id = format!("remote:{path}");
                    if let Some(tab) = self.editor_tabs.iter_mut().find(|t| t.id == id) {
                        tab.saved_content = tab.content.clone();
                        tab.remote_sha = Some(sha);
                    }
                    self.editor_ui.status_hint = format!("Saved {path} to GitHub");
                    self.log(LogLevel::Success, format!("GitHub commit: {message} ({path})"));
                    self.load_remote_tree();
                }
                WorkerEvent::RepoSettingsLoaded(settings) => {
                    self.busy = false;
                    self.repo_control_state.topics_input = settings.topics.join(", ");
                    self.repo_control_state.settings_draft = Some(settings);
                }
                WorkerEvent::RepoSettingsUpdated(settings) => {
                    self.busy = false;
                    self.repo_control_state.topics_input = settings.topics.join(", ");
                    let updated_name = settings.full_name.clone();
                    let new_desc = settings.description.clone();
                    let new_priv = settings.private;
                    let new_def = settings.default_branch.clone();
                    self.repo_control_state.settings_draft = Some(settings);
                    if let Some(r) = self.repos.iter_mut().find(|r| r.full_name == updated_name) {
                        r.description = new_desc;
                        r.private = new_priv;
                        r.default_branch = new_def;
                    }
                    self.log(LogLevel::Success, format!("Updated GitHub settings for {updated_name}"));
                }
                WorkerEvent::WorkflowRunsLoaded(runs) => {
                    self.busy = false;
                    self.workflow_runs = runs;
                }
                WorkerEvent::LocalBranchesLoaded(branches) => {
                    self.local_branches = branches;
                    if let Some(dir) = &self.project_dir {
                        self.stashes = git_engine::list_stashes(dir);
                    }
                }
                WorkerEvent::CommandOutput {
                    command,
                    stdout,
                    stderr,
                    success,
                } => {
                    self.busy = false;
                    if !stdout.is_empty() {
                        self.log(
                            if success { LogLevel::Info } else { LogLevel::Warning },
                            stdout,
                        );
                    }
                    if !stderr.is_empty() {
                        self.log(
                            if success { LogLevel::Warning } else { LogLevel::Error },
                            stderr,
                        );
                    }
                    if success {
                        self.log(LogLevel::Success, format!("Done: git {command}"));
                        self.rescan_project();
                    } else {
                        self.log(LogLevel::Error, format!("Failed: git {command}"));
                    }
                }
                WorkerEvent::FilesChangedExternally => {
                    self.log(LogLevel::Info, "Workspace changed on disk; rescanned");
                    self.rescan_project();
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

    // ── IDE Realtime Workspace, Editor, Remote Repo Control & Terminal ──────

    pub(crate) fn toggle_theme(&mut self) {
        self.cfg.theme_mode = match self.cfg.theme_mode {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        };
        self.applied_theme = None;
        let _ = config::save_config(&self.cfg);
    }

    pub(crate) fn poll_fs_watcher(&mut self) {
        if self.busy || self.project_dir.is_none() || self._temp_dir.is_some() {
            return;
        }
        if self.last_watch_poll.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_watch_poll = Instant::now();
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        let Some(prev) = self.last_snapshot.clone() else {
            self.last_snapshot = Some(watcher::DirSnapshot::capture(&dir));
            return;
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let next = watcher::DirSnapshot::capture(&dir);
            if prev.has_changes(&next) {
                let _ = tx.send(WorkerEvent::FilesChangedExternally);
            }
        });
    }

    pub(crate) fn refresh_local_branches(&self) {
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        if !git_engine::is_git_repo(&dir) {
            return;
        }
        let tx = self.tx.clone();
        thread::spawn(move || {
            let branches = git_engine::list_branches_detailed(&dir);
            let _ = tx.send(WorkerEvent::LocalBranchesLoaded(branches));
        });
    }

    pub(crate) fn load_remote_tree(&mut self) {
        let Some(repo) = self.selected_repo().cloned() else {
            return;
        };
        let branch = if self.target_branch.trim().is_empty() {
            repo.default_branch.clone()
        } else {
            self.target_branch.trim().to_string()
        };
        self.spawn_api(move |t| {
            github_api::list_repo_tree(t, &repo.full_name, &branch).map(WorkerEvent::RemoteTreeLoaded)
        });
    }

    pub(crate) fn load_repo_settings(&mut self) {
        let Some(repo) = self.selected_repo().cloned() else {
            return;
        };
        self.spawn_api(move |t| {
            github_api::get_repo_settings(t, &repo.full_name).map(WorkerEvent::RepoSettingsLoaded)
        });
    }

    pub(crate) fn load_workflow_runs(&mut self) {
        let Some(repo) = self.selected_repo().cloned() else {
            return;
        };
        self.spawn_api(move |t| {
            github_api::list_workflow_runs(t, &repo.full_name, 10)
                .map(WorkerEvent::WorkflowRunsLoaded)
        });
    }

    pub(crate) fn open_local_file_in_editor(&mut self, file_idx: usize) {
        let Some(file) = self.files.get(file_idx).cloned() else {
            return;
        };
        let id = format!("local:{}", file.rel_path);
        if let Some(pos) = self.editor_tabs.iter().position(|t| t.id == id) {
            self.active_editor_idx = Some(pos);
            self.active_tab = CenterTab::Editor;
            return;
        }
        let content = std::fs::read_to_string(&file.abs_path).unwrap_or_else(|_| {
            scanner::read_preview(&file.abs_path, 256 * 1024)
        });
        let title = file
            .abs_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| file.rel_path.clone());
        self.editor_tabs.push(EditorTab {
            id,
            title,
            path: file.rel_path,
            is_remote: false,
            remote_sha: None,
            content: content.clone(),
            saved_content: content,
        });
        self.active_editor_idx = Some(self.editor_tabs.len() - 1);
        self.active_tab = CenterTab::Editor;
    }

    pub(crate) fn open_remote_file_in_editor(&mut self, path: String) {
        let Some(repo) = self.selected_repo().cloned() else {
            self.log(LogLevel::Warning, "Select a repository first");
            return;
        };
        let branch = if self.target_branch.trim().is_empty() {
            repo.default_branch.clone()
        } else {
            self.target_branch.trim().to_string()
        };
        self.spawn_api(move |t| {
            let (content, sha) = github_api::get_remote_file(t, &repo.full_name, &path, &branch)?;
            Ok(WorkerEvent::RemoteFileLoaded { path, content, sha })
        });
    }

    pub(crate) fn save_active_editor_tab(&mut self, and_push: bool) {
        let Some(idx) = self.active_editor_idx else {
            return;
        };
        let Some(tab) = self.editor_tabs.get(idx).cloned() else {
            return;
        };
        if tab.is_remote {
            let Some(repo) = self.selected_repo().cloned() else {
                self.log(LogLevel::Warning, "Select a repository first");
                return;
            };
            let branch = if self.target_branch.trim().is_empty() {
                repo.default_branch.clone()
            } else {
                self.target_branch.trim().to_string()
            };
            let msg = if self.commit_message.trim().is_empty() {
                format!("chore: update {}", tab.path)
            } else {
                self.commit_message.trim().to_string()
            };
            let path = tab.path.clone();
            let content = tab.content.clone();
            let sha = tab.remote_sha.clone();
            self.spawn_api(move |t| {
                let new_sha = github_api::put_remote_file(
                    t,
                    &repo.full_name,
                    &path,
                    &content,
                    &msg,
                    &branch,
                    sha.as_deref(),
                )?;
                Ok(WorkerEvent::RemoteFileSaved {
                    path,
                    sha: new_sha,
                    message: msg,
                })
            });
            return;
        }

        let Some(dir) = self.project_dir.clone() else {
            self.log(LogLevel::Warning, "No local project loaded");
            return;
        };
        match watcher::save_file(&dir, &tab.path, &tab.content) {
            Ok(()) => {
                if let Some(t) = self.editor_tabs.get_mut(idx) {
                    t.saved_content = t.content.clone();
                }
                self.editor_ui.status_hint = format!("Saved {}", tab.path);
                self.log(LogLevel::Success, format!("Saved {}", tab.path));
                self.rescan_project();
                if and_push {
                    for f in &mut self.files {
                        if f.rel_path == tab.path {
                            f.selected = true;
                        }
                    }
                    if self.commit_message.trim().is_empty() {
                        self.commit_message = format!("chore: update {}", tab.path);
                    }
                    self.trigger_push(false);
                }
            }
            Err(e) => {
                self.editor_ui.status_hint = format!("Save error: {e}");
                self.log(LogLevel::Error, format!("Save failed: {e:#}"));
            }
        }
    }

    pub(crate) fn handle_editor_action(&mut self, action: EditorAction) {
        match action {
            EditorAction::SaveActive => self.save_active_editor_tab(false),
            EditorAction::SaveAndPushActive => self.save_active_editor_tab(true),
            EditorAction::CloseTab(idx) => {
                if idx < self.editor_tabs.len() {
                    self.editor_tabs.remove(idx);
                    if self.editor_tabs.is_empty() {
                        self.active_editor_idx = None;
                    } else if let Some(cur) = self.active_editor_idx {
                        if cur >= self.editor_tabs.len() {
                            self.active_editor_idx = Some(self.editor_tabs.len() - 1);
                        }
                    }
                }
            }
            EditorAction::ReloadActive => {
                if let Some(tab) = self.active_editor_idx.and_then(|i| self.editor_tabs.get(i)).cloned() {
                    if tab.is_remote {
                        self.open_remote_file_in_editor(tab.path);
                    } else if let Some(dir) = &self.project_dir {
                        if let Ok(content) = std::fs::read_to_string(dir.join(&tab.path)) {
                            if let Some(t) = self.editor_tabs.iter_mut().find(|x| x.id == tab.id) {
                                t.content = content.clone();
                                t.saved_content = content;
                            }
                            self.editor_ui.status_hint = format!("Reloaded {}", tab.path);
                        }
                    }
                }
            }
            EditorAction::CopyPath(path) => {
                self.editor_ui.status_hint = format!("Copied {path}");
            }
        }
    }

    pub(crate) fn handle_explorer_action(&mut self, action: ExplorerAction) {
        match action {
            ExplorerAction::OpenLocalFile(idx) => {
                self.selected_file_idx = Some(idx);
                self.update_selected_file_views();
                self.open_local_file_in_editor(idx);
            }
            ExplorerAction::OpenRemoteFile(path) => {
                self.open_remote_file_in_editor(path);
            }
            ExplorerAction::CreateFile { parent, name, is_remote } => {
                let rel = if parent.trim().is_empty() {
                    name.trim().to_string()
                } else {
                    format!("{}/{}", parent.trim_end_matches('/'), name.trim())
                };
                if is_remote {
                    let Some(repo) = self.selected_repo().cloned() else {
                        self.log(LogLevel::Warning, "Select a repository first");
                        return;
                    };
                    let branch = if self.target_branch.trim().is_empty() {
                        repo.default_branch.clone()
                    } else {
                        self.target_branch.trim().to_string()
                    };
                    let msg = format!("feat: create {rel}");
                    self.spawn_api(move |t| {
                        let sha = github_api::put_remote_file(t, &repo.full_name, &rel, "", &msg, &branch, None)?;
                        Ok(WorkerEvent::RemoteFileSaved { path: rel, sha, message: msg })
                    });
                } else if let Some(dir) = self.project_dir.clone() {
                    match watcher::create_file(&dir, &rel, "") {
                        Ok(_) => {
                            self.log(LogLevel::Success, format!("Created {rel}"));
                            self.rescan_project();
                        }
                        Err(e) => self.log(LogLevel::Error, format!("{e:#}")),
                    }
                }
            }
            ExplorerAction::CreateFolder { parent, name } => {
                let rel = if parent.trim().is_empty() {
                    name.trim().to_string()
                } else {
                    format!("{}/{}", parent.trim_end_matches('/'), name.trim())
                };
                if let Some(dir) = self.project_dir.clone() {
                    match watcher::create_dir(&dir, &rel) {
                        Ok(_) => {
                            self.log(LogLevel::Success, format!("Created folder {rel}"));
                            self.rescan_project();
                        }
                        Err(e) => self.log(LogLevel::Error, format!("{e:#}")),
                    }
                }
            }
            ExplorerAction::RenamePath { old_path, new_path, is_remote } => {
                if is_remote {
                    self.log(LogLevel::Warning, "Remote rename: use local workspace or delete & recreate");
                } else if let Some(dir) = self.project_dir.clone() {
                    match watcher::rename_path(&dir, &old_path, &new_path) {
                        Ok(_) => {
                            self.log(LogLevel::Success, format!("Renamed {old_path} -> {new_path}"));
                            self.rescan_project();
                        }
                        Err(e) => self.log(LogLevel::Error, format!("{e:#}")),
                    }
                }
            }
            ExplorerAction::DeletePath { path, is_remote } => {
                if is_remote {
                    let Some(repo) = self.selected_repo().cloned() else {
                        return;
                    };
                    let Some(entry) = self.remote_tree.iter().find(|e| e.path == path).cloned() else {
                        return;
                    };
                    let branch = if self.target_branch.trim().is_empty() {
                        repo.default_branch.clone()
                    } else {
                        self.target_branch.trim().to_string()
                    };
                    let msg = format!("chore: delete {path}");
                    self.spawn_api(move |t| {
                        github_api::delete_remote_file(t, &repo.full_name, &path, &msg, &branch, &entry.sha)?;
                        Ok(WorkerEvent::RemoteTreeLoaded(
                            github_api::list_repo_tree(t, &repo.full_name, &branch)?,
                        ))
                    });
                } else if let Some(dir) = self.project_dir.clone() {
                    match watcher::delete_path(&dir, &path) {
                        Ok(()) => {
                            self.log(LogLevel::Success, format!("Deleted {path}"));
                            self.rescan_project();
                        }
                        Err(e) => self.log(LogLevel::Error, format!("{e:#}")),
                    }
                }
            }
            ExplorerAction::DuplicateLocal(path) => {
                if let Some(dir) = self.project_dir.clone() {
                    match watcher::duplicate_file(&dir, &path) {
                        Ok(dest) => {
                            self.log(LogLevel::Success, format!("Duplicated to {}", dest.display()));
                            self.rescan_project();
                        }
                        Err(e) => self.log(LogLevel::Error, format!("{e:#}")),
                    }
                }
            }
            ExplorerAction::AddToGitignore(pattern) => {
                if let Some(dir) = self.project_dir.clone() {
                    match git_engine::append_gitignore_entry(&dir, &pattern) {
                        Ok(()) => {
                            self.log(LogLevel::Success, format!("Added '{pattern}' to .gitignore"));
                            self.rescan_project();
                        }
                        Err(e) => self.log(LogLevel::Error, format!("{e:#}")),
                    }
                }
            }
            ExplorerAction::CopyPath(path) => {
                self.log(LogLevel::Info, format!("Copied path: {path}"));
            }
        }
    }

    pub(crate) fn handle_repo_control_action(&mut self, action: RepoControlAction) {
        match action {
            RepoControlAction::ReloadSettings => self.load_repo_settings(),
            RepoControlAction::SaveSettings(settings) => {
                self.spawn_api(move |t| {
                    github_api::update_repo_settings(t, &settings).map(WorkerEvent::RepoSettingsUpdated)
                });
            }
            RepoControlAction::ReloadWorkflows => self.load_workflow_runs(),
            RepoControlAction::RerunWorkflow(run_id) => {
                let Some(repo) = self.selected_repo().cloned() else {
                    return;
                };
                self.spawn_api(move |t| {
                    github_api::rerun_workflow_run(t, &repo.full_name, run_id)?;
                    github_api::list_workflow_runs(t, &repo.full_name, 10)
                        .map(WorkerEvent::WorkflowRunsLoaded)
                });
            }
            RepoControlAction::ReloadBranches => self.refresh_local_branches(),
            RepoControlAction::CreateBranch { name, checkout } => {
                self.run_branch_op(move |dir, tx| git_engine::create_branch(dir, &name, checkout, |e| { let _ = tx.send(WorkerEvent::Log(e)); }));
            }
            RepoControlAction::SwitchBranch(name) => {
                self.run_branch_op(move |dir, tx| git_engine::switch_branch(dir, &name, |e| { let _ = tx.send(WorkerEvent::Log(e)); }));
            }
            RepoControlAction::DeleteBranch { name, force } => {
                self.run_branch_op(move |dir, tx| git_engine::delete_branch(dir, &name, force, |e| { let _ = tx.send(WorkerEvent::Log(e)); }));
            }
            RepoControlAction::RenameBranch { old_name, new_name } => {
                self.run_branch_op(move |dir, tx| git_engine::rename_branch(dir, &old_name, &new_name, |e| { let _ = tx.send(WorkerEvent::Log(e)); }));
            }
            RepoControlAction::ApplyStash { stash_ref, pop } => {
                self.run_branch_op(move |dir, tx| git_engine::apply_stash_ref(dir, &stash_ref, pop, |e| { let _ = tx.send(WorkerEvent::Log(e)); }));
            }
            RepoControlAction::DropStash(stash_ref) => {
                self.run_branch_op(move |dir, tx| git_engine::drop_stash_ref(dir, &stash_ref, |e| { let _ = tx.send(WorkerEvent::Log(e)); }));
            }
            RepoControlAction::CopyUrl(url) => {
                self.last_url = Some(url.clone());
                self.log(LogLevel::Info, format!("Copied URL: {url}"));
            }
        }
    }

    fn run_branch_op(
        &mut self,
        op: impl FnOnce(&std::path::Path, &std::sync::mpsc::Sender<WorkerEvent>) -> anyhow::Result<String>
            + Send
            + 'static,
    ) {
        let Some(dir) = self.project_dir.clone() else {
            self.log(LogLevel::Warning, "No local project loaded");
            return;
        };
        self.busy = true;
        self.console_open = true;
        let tx = self.tx.clone();
        thread::spawn(move || match op(&dir, &tx) {
            Ok(msg) => {
                let _ = tx.send(WorkerEvent::SyncCompleted(msg));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::PushFailed(format!("{e:#}")));
            }
        });
    }

    pub(crate) fn run_terminal_command(&mut self, raw_cmd: String) {
        let cmd = raw_cmd.trim().to_string();
        if cmd.is_empty() {
            return;
        }
        let Some(dir) = self.project_dir.clone() else {
            self.log(LogLevel::Warning, "Open a local project to run git commands");
            return;
        };
        config::push_recent(&mut self.cfg.command_history, cmd.clone(), 50);
        let _ = config::save_config(&self.cfg);
        let token = self.active_token.clone();
        self.busy = true;
        self.console_open = true;
        self.log(LogLevel::Command, format!("$ git {cmd}"));
        let tx = self.tx.clone();
        thread::spawn(move || {
            let (stdout, stderr, success) =
                git_engine::run_custom_git_command(&dir, &cmd, token.as_deref());
            let _ = tx.send(WorkerEvent::CommandOutput {
                command: cmd,
                stdout,
                stderr,
                success,
            });
        });
    }

    pub(crate) fn handle_palette_action(&mut self, action: PaletteAction) {
        match action {
            PaletteAction::OpenFolder => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.load_dropped_path(dir);
                }
            }
            PaletteAction::OpenPatch => {
                if let Some(files) = rfd::FileDialog::new()
                    .add_filter("Patch / Diff", &["patch", "diff"])
                    .pick_files()
                {
                    self.load_patch_files(files);
                }
            }
            PaletteAction::Rescan => self.rescan_project(),
            PaletteAction::ToggleLog => self.console_open = !self.console_open,
            PaletteAction::ToggleTheme => self.toggle_theme(),
            PaletteAction::SwitchTab(tab) => {
                self.active_tab = tab;
                if tab == CenterTab::RepoControl {
                    self.load_repo_settings();
                    self.load_workflow_runs();
                    self.refresh_local_branches();
                }
            }
            PaletteAction::RunSync(op) => self.run_sync_op(op),
            PaletteAction::OpenSettings => self.settings_open = true,
            PaletteAction::PushDryRun => self.trigger_push(true),
            PaletteAction::PushNow => self.trigger_push(false),
        }
    }

    pub(crate) fn paste_patch_from_clipboard(&mut self, text: &str) {
        match patch::parse_pasted_patch(text, "clipboard.patch", self.cfg.scan_secrets_before_push) {
            Ok(parsed) => {
                self.commit_message = parsed.suggested_commit_message();
                if let Some(desc) = &parsed.description {
                    self.commit_description = desc.clone();
                }
                self.patch_apply_method = if parsed.is_mbox {
                    PatchApplyMethod::GitAm
                } else {
                    PatchApplyMethod::ApplyAndCommit
                };
                self.patch_conflicts.clear();
                self.loaded_patches.push(parsed);
                self.selected_patch_idx = Some(self.loaded_patches.len() - 1);
                self.active_tab = CenterTab::Patch;
                self.log(LogLevel::Success, "Imported patch from clipboard");
            }
            Err(e) => self.log(LogLevel::Error, format!("Clipboard patch error: {e:#}")),
        }
    }
}
