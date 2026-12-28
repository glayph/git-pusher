use crate::core::{config, git_engine, github_api, scanner};
use crate::models::{
    AccountProfile, AppConfig, CenterTab, FileEntry, LogEntry, LogLevel, PushMode, PushProfile,
    RepoInfo, WorkerEvent,
};
use crate::ui::{center_panel, console_drawer, explorer, push_panel, settings_modal, theme, top_bar};
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use tempfile::TempDir;

pub struct GitPushApp {
    cfg: AppConfig,
    active_token: Option<String>,
    token_input: String,
    token_status: String,
    settings_open: bool,
    console_open: bool,
    busy: bool,

    // Project state
    _temp_dir: Option<TempDir>,
    project_dir: Option<PathBuf>,
    project_label: String,
    files: Vec<FileEntry>,
    selected_file_idx: Option<usize>,
    file_search: String,
    preview_text: String,
    diff_text: String,

    // GitHub state
    repos: Vec<RepoInfo>,
    selected_repo: Option<usize>,
    branches: Vec<String>,

    // Navigation & Push panel
    active_tab: CenterTab,
    remote_name: String,
    target_branch: String,
    push_mode: PushMode,
    commit_message: String,
    commit_description: String,
    amend: bool,
    optional_tag: String,

    // Admin / PR / Release fields
    new_repo_name: String,
    new_repo_desc: String,
    new_repo_private: bool,
    pr_title: String,
    pr_base: String,
    pr_body: String,
    rel_tag: String,
    rel_name: String,
    rel_notes: String,

    // Logs & worker channel
    logs: Vec<LogEntry>,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

impl GitPushApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let cfg = config::load_config();
        let (tx, rx) = mpsc::channel();
        let mut logs = vec![LogEntry::new(
            LogLevel::Info,
            "GitPush Studio initialized (Pure Rust + Frosted UI).",
        )];

        let mut active_token = None;
        let mut token_status = String::new();
        if let Some(acc_id) = cfg.default_account_id.as_deref() {
            match config::load_token(acc_id) {
                Ok(tok) => {
                    token_status = "Loaded token from OS Keychain.".to_string();
                    active_token = Some(tok.clone());
                    let tx_clone = tx.clone();
                    thread::spawn(move || match github_api::list_repos(&tok) {
                        Ok(repos) => {
                            let _ = tx_clone.send(WorkerEvent::ReposLoaded(repos));
                        }
                        Err(e) => {
                            let _ = tx_clone.send(WorkerEvent::Log(LogEntry::new(
                                LogLevel::Warning,
                                format!("Could not auto-refresh repos: {e}"),
                            )));
                        }
                    });
                }
                Err(e) => {
                    logs.push(LogEntry::new(LogLevel::Warning, format!("Keychain note: {e}")));
                }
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
            project_label: "No project loaded".to_string(),
            files: Vec::new(),
            selected_file_idx: None,
            file_search: String::new(),
            preview_text: String::new(),
            diff_text: String::new(),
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

    fn log(&mut self, level: LogLevel, msg: impl Into<String>) {
        self.logs.push(LogEntry::new(level, msg));
    }

    fn rescan_project(&mut self) {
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
        self.selected_file_idx = if self.files.is_empty() { None } else { Some(0) };
        if let Some(branch) = git_engine::current_branch(&dir) {
            self.target_branch = branch;
        }
        self.update_selected_file_views();
        self.log(
            LogLevel::Info,
            format!("Scanned {} file(s) from {}", self.files.len(), self.project_label),
        );
    }

    fn update_selected_file_views(&mut self) {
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

    fn poll_events(&mut self) {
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
                    if let Some(tok) = self.active_token.as_deref() {
                        if let Err(e) = config::store_token(&acc_id, tok) {
                            self.log(LogLevel::Warning, format!("Keychain save warning: {e}"));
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
                    self.token_status = format!("Connected as @{username}");
                    self.repos = repos;
                    self.token_input.clear();
                    self.log(LogLevel::Success, format!("Authenticated with GitHub as @{username}."));
                }
                WorkerEvent::TokenError(err) => {
                    self.busy = false;
                    self.token_status = format!("Error: {err}");
                    self.log(LogLevel::Error, err);
                }
                WorkerEvent::ReposLoaded(repos) => {
                    self.busy = false;
                    self.log(LogLevel::Info, format!("Loaded {} repository/repositories.", repos.len()));
                    self.repos = repos;
                }
                WorkerEvent::RepoCreated(repo) => {
                    self.busy = false;
                    self.log(LogLevel::Success, format!("Created repository {}", repo.full_name));
                    self.repos.insert(0, repo);
                    self.selected_repo = Some(0);
                    self.new_repo_name.clear();
                    self.new_repo_desc.clear();
                }
                WorkerEvent::BranchesLoaded(branches) => {
                    self.branches = branches;
                }
                WorkerEvent::DiffLoaded { path: _, content } => {
                    self.diff_text = content;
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
                    self.log(LogLevel::Error, format!("Push failed: {err}"));
                }
                WorkerEvent::PrCreated(url) => {
                    self.busy = false;
                    self.log(LogLevel::Success, format!("PR created: {url}"));
                }
                WorkerEvent::ReleaseCreated(url) => {
                    self.busy = false;
                    self.log(LogLevel::Success, format!("Release published: {url}"));
                }
            }
        }
    }

    fn trigger_push(&mut self, dry_run: bool) {
        let Some(project_dir) = self.project_dir.clone() else {
            self.log(LogLevel::Warning, "Load a folder, files, or ZIP archive first.");
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)).cloned() else {
            self.log(LogLevel::Warning, "Select a target GitHub repository first.");
            return;
        };
        let Some(token) = self.active_token.clone() else {
            self.settings_open = true;
            self.log(LogLevel::Warning, "Connect your GitHub token in Settings first.");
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

        let req = git_engine::PushRequest {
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
                            "Created automatically by GitPush Studio.",
                        ) {
                            Ok(url) => {
                                let _ = tx.send(WorkerEvent::PrCreated(url));
                            }
                            Err(e) => {
                                let _ = tx.send(WorkerEvent::Log(LogEntry::new(
                                    LogLevel::Warning,
                                    format!("Push succeeded, but PR failed: {e}"),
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
}

impl eframe::App for GitPushApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        let palette = theme::apply_frosted_theme(ctx, &self.cfg.theme, self.cfg.frosted_opacity);

        let connected_user = self.cfg.accounts.first().map(|a| a.username.as_str());

        let top_act = top_bar::show(
            ctx,
            &self.project_label,
            &self.repos,
            &mut self.selected_repo,
            &mut self.active_tab,
            connected_user,
            self.busy,
            &palette,
        );

        if top_act.open_settings {
            self.settings_open = true;
        }
        if top_act.open_folder {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                self._temp_dir = None;
                self.project_label = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Folder".to_string());
                self.project_dir = Some(dir);
                self.rescan_project();
            }
        }
        if top_act.open_files {
            if let Some(files) = rfd::FileDialog::new().pick_files() {
                if !files.is_empty() {
                    match scanner::stage_individual_files(&files) {
                        Ok((tmp, root)) => {
                            self._temp_dir = Some(tmp);
                            self.project_label = format!("{} selected file(s)", files.len());
                            self.project_dir = Some(root);
                            self.rescan_project();
                        }
                        Err(e) => self.log(LogLevel::Error, format!("Failed to load files: {e}")),
                    }
                }
            }
        }
        if top_act.open_zip {
            if let Some(zip_path) = rfd::FileDialog::new().add_filter("ZIP archive", &["zip"]).pick_file() {
                match scanner::extract_zip(&zip_path, self.cfg.flatten_zip_root) {
                    Ok((tmp, root)) => {
                        self._temp_dir = Some(tmp);
                        self.project_label = zip_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "archive.zip".to_string());
                        self.project_dir = Some(root);
                        self.rescan_project();
                    }
                    Err(e) => self.log(LogLevel::Error, format!("ZIP extraction failed: {e}")),
                }
            }
        }
        if top_act.refresh_repos {
            if let Some(tok) = self.active_token.clone() {
                self.busy = true;
                let tx = self.tx.clone();
                thread::spawn(move || match github_api::list_repos(&tok) {
                    Ok(repos) => {
                        let _ = tx.send(WorkerEvent::ReposLoaded(repos));
                    }
                    Err(e) => {
                        let _ = tx.send(WorkerEvent::TokenError(e.to_string()));
                    }
                });
            } else {
                self.settings_open = true;
            }
        }
        if let Some(idx) = top_act.repo_changed {
            if let (Some(repo), Some(tok)) = (self.repos.get(idx).cloned(), self.active_token.clone()) {
                self.pr_base = repo.default_branch.clone();
                self.target_branch = repo.default_branch.clone();
                let tx = self.tx.clone();
                thread::spawn(move || {
                    if let Ok(branches) = github_api::list_branches(&tok, &repo.full_name) {
                        let _ = tx.send(WorkerEvent::BranchesLoaded(branches));
                    }
                });
            }
        }

        console_drawer::show(ctx, &mut self.console_open, &mut self.logs, &palette);

        let exp_act = explorer::show(
            ctx,
            &mut self.files,
            &mut self.selected_file_idx,
            &mut self.file_search,
            &palette,
        );
        if exp_act.rescan {
            self.rescan_project();
        }
        if exp_act.selected_file_idx.is_some() {
            self.update_selected_file_views();
        }

        let selected_count = self.files.iter().filter(|f| f.selected).count();
        let secret_warnings = self.files.iter().filter(|f| f.secret_warning.is_some()).count();

        let push_act = push_panel::show(
            ctx,
            &self.branches,
            &mut self.target_branch,
            &mut self.remote_name,
            &mut self.push_mode,
            &mut self.commit_message,
            &mut self.commit_description,
            &mut self.amend,
            &mut self.optional_tag,
            &self.cfg.profiles,
            &mut self.cfg.active_profile_index,
            selected_count,
            secret_warnings,
            self.busy,
            &palette,
        );
        if push_act.run_dry_run {
            self.trigger_push(true);
        }
        if push_act.run_push {
            self.trigger_push(false);
        }
        if push_act.save_profile {
            let prof_name = format!("{} -> {}", self.remote_name.trim(), self.target_branch.trim());
            self.cfg.profiles.push(PushProfile {
                name: prof_name.clone(),
                remote: self.remote_name.trim().to_string(),
                target_branch: self.target_branch.trim().to_string(),
                push_mode: self.push_mode.clone(),
                auto_create_pr: self.push_mode == PushMode::NewBranchWithPr,
                create_tag: !self.optional_tag.trim().is_empty(),
                ignore_patterns: vec![".env".into(), "node_modules/".into(), "target/".into()],
            });
            self.cfg.active_profile_index = self.cfg.profiles.len() - 1;
            let _ = config::save_config(&self.cfg);
            self.log(LogLevel::Success, format!("Saved push profile '{prof_name}'."));
        }

        let selected_file = self.selected_file_idx.and_then(|i| self.files.get(i));
        let selected_repo_ref = self.selected_repo.and_then(|i| self.repos.get(i));

        let center_act = center_panel::show(
            ctx,
            self.active_tab,
            selected_file,
            &self.preview_text,
            &self.diff_text,
            selected_repo_ref,
            &self.target_branch,
            &mut self.new_repo_name,
            &mut self.new_repo_desc,
            &mut self.new_repo_private,
            &mut self.pr_title,
            &mut self.pr_base,
            &mut self.pr_body,
            &mut self.rel_tag,
            &mut self.rel_name,
            &mut self.rel_notes,
            &palette,
        );

        if let Some((name, desc, private)) = center_act.create_repo {
            if let Some(tok) = self.active_token.clone() {
                self.busy = true;
                let tx = self.tx.clone();
                thread::spawn(move || match github_api::create_repo(&tok, &name, &desc, private) {
                    Ok(repo) => {
                        let _ = tx.send(WorkerEvent::RepoCreated(repo));
                    }
                    Err(e) => {
                        let _ = tx.send(WorkerEvent::PushFailed(e.to_string()));
                    }
                });
            }
        }
        if let Some((title, head, base, body)) = center_act.create_pr {
            if let (Some(tok), Some(repo)) = (self.active_token.clone(), selected_repo_ref.cloned()) {
                self.busy = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match github_api::create_pull_request(&tok, &repo.full_name, &title, &head, &base, &body) {
                        Ok(url) => {
                            let _ = tx.send(WorkerEvent::PrCreated(url));
                        }
                        Err(e) => {
                            let _ = tx.send(WorkerEvent::PushFailed(e.to_string()));
                        }
                    }
                });
            }
        }
        if let Some((tag, name, notes)) = center_act.create_release {
            if let (Some(tok), Some(repo)) = (self.active_token.clone(), selected_repo_ref.cloned()) {
                self.busy = true;
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match github_api::create_release(&tok, &repo.full_name, &tag, &name, &notes) {
                        Ok(url) => {
                            let _ = tx.send(WorkerEvent::ReleaseCreated(url));
                        }
                        Err(e) => {
                            let _ = tx.send(WorkerEvent::PushFailed(e.to_string()));
                        }
                    }
                });
            }
        }

        let set_act = settings_modal::show(
            ctx,
            &mut self.settings_open,
            &mut self.cfg,
            &mut self.token_input,
            &self.token_status,
            self.busy,
            &palette,
        );
        if let Some(tok) = set_act.verify_token {
            self.active_token = Some(tok.clone());
            self.busy = true;
            self.token_status = "Verifying token with GitHub...".to_string();
            let tx = self.tx.clone();
            thread::spawn(move || match github_api::verify_token(&tok) {
                Ok((username, scopes)) => {
                    let repos = github_api::list_repos(&tok).unwrap_or_default();
                    let _ = tx.send(WorkerEvent::TokenVerified {
                        username,
                        scopes,
                        repos,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerEvent::TokenError(e.to_string()));
                }
            });
        }
        if set_act.save_config {
            match config::save_config(&self.cfg) {
                Ok(()) => self.log(LogLevel::Success, "Preferences saved."),
                Err(e) => self.log(LogLevel::Error, format!("Failed to save config: {e}")),
            }
        }
        if set_act.disconnect_account {
            if let Some(acc_id) = self.cfg.default_account_id.take() {
                let _ = config::delete_token(&acc_id);
            }
            self.cfg.accounts.clear();
            self.active_token = None;
            self.repos.clear();
            self.selected_repo = None;
            self.token_status = "Disconnected.".to_string();
            let _ = config::save_config(&self.cfg);
            self.log(LogLevel::Info, "Disconnected GitHub account.");
        }

        if self.busy {
            ctx.request_repaint();
        }
    }
}
