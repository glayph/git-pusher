use crate::core::{config, git_engine, github_api, scanner};
use crate::models::{
    AccountProfile, AppConfig, CenterTab, FileEntry, LogEntry, LogLevel, PushMode, PushProfile,
    RepoInfo, WorkerEvent,
};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use tempfile::TempDir;

pub struct GitPushApp {
    pub(crate) cfg: AppConfig,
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
    pub(crate) preview_text: String,
    pub(crate) diff_text: String,
    pub(crate) history_text: String,

    // GitHub state
    pub(crate) repos: Vec<RepoInfo>,
    pub(crate) selected_repo: Option<usize>,
    pub(crate) branches: Vec<String>,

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

        let mut active_token = None;
        let mut token_status = String::new();
        if let Some(acc_id) = cfg.default_account_id.as_deref() {
            if let Ok(tok) = config::load_token(acc_id) {
                token_status = "Keychain loaded".to_string();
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
            preview_text: String::new(),
            diff_text: String::new(),
            history_text: String::new(),
            repos: Vec::new(),
            selected_repo: None,
            branches: vec![default_branch.clone()],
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
        if path.is_dir() {
            self._temp_dir = None;
            self.project_label = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "folder".to_string());
            self.project_dir = Some(path);
            self.rescan_project();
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
        self.history_text.clear();
        self.update_selected_file_views();
        self.refresh_history();
    }

    pub(crate) fn refresh_history(&self) {
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let hist = git_engine::read_history(&dir, 30);
            let _ = tx.send(WorkerEvent::HistoryLoaded(hist));
        });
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
                    self.cfg.default_account_id = Some(acc_id.clone());
                    self.cfg.accounts = vec![AccountProfile {
                        id: acc_id,
                        label: username.clone(),
                        username: username.clone(),
                        scopes,
                    }];
                    let _ = config::save_config(&self.cfg);
                    self.token_status = format!("@{username}");
                    self.repos = repos;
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
                WorkerEvent::HistoryLoaded(hist) => {
                    self.history_text = hist;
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
                    self.log(LogLevel::Success, format!("PR: {url}"));
                }
                WorkerEvent::ReleaseCreated(url) => {
                    self.busy = false;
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
        let account = self.cfg.accounts.first().map(|a| a.username.clone()).unwrap_or_default();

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
        if paths.len() == 1 {
            self.load_dropped_path(paths[0].clone());
        } else if !paths.is_empty() {
            match scanner::stage_individual_files(&paths) {
                Ok((tmp, root)) => {
                    self._temp_dir = Some(tmp);
                    self.project_label = format!("{} files", paths.len());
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

    pub(crate) fn disconnect(&mut self) {
        if let Some(id) = self.cfg.default_account_id.take() {
            let _ = config::delete_token(&id);
        }
        self.cfg.accounts.clear();
        self.active_token = None;
        self.repos.clear();
        self.selected_repo = None;
        self.token_status = "Disconnected".to_string();
        self.save();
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
