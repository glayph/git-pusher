use crate::core::{config, git_engine, github_api, scanner};
use crate::models::{
    AccountProfile, AppConfig, CenterTab, FileEntry, LogEntry, LogLevel, PushMode, PushProfile,
    RepoInfo, SidebarView, ThemeMode, WorkerEvent,
};
use crate::ui::command_palette::PaletteCommand;
use crate::ui::{
    activity_bar, center_panel, command_palette, console_drawer, explorer, push_panel,
    settings_modal, theme, top_bar,
};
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
    palette_open: bool,
    palette_query: String,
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
    history_text: String,

    // GitHub state
    repos: Vec<RepoInfo>,
    selected_repo: Option<usize>,
    branches: Vec<String>,

    // Navigation & Push panel
    active_sidebar: SidebarView,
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
        let logs = vec![LogEntry::new(LogLevel::Info, "Ready")];

        let mut active_token = None;
        let mut token_status = String::new();
        if let Some(acc_id) = cfg.default_account_id.as_deref() {
            if let Ok(tok) = config::load_token(acc_id) {
                token_status = "Keychain loaded".to_string();
                active_token = Some(tok.clone());
                let tx_clone = tx.clone();
                thread::spawn(move || {
                    if let Ok(repos) = github_api::list_repos(&tok) {
                        let _ = tx_clone.send(WorkerEvent::ReposLoaded(repos));
                    }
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
            palette_open: false,
            palette_query: String::new(),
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
            active_sidebar: SidebarView::Explorer,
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

    fn load_dropped_path(&mut self, path: PathBuf) {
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
        self.refresh_history();
    }

    fn refresh_history(&self) {
        let Some(dir) = self.project_dir.clone() else {
            return;
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let hist = git_engine::read_history(&dir, 30);
            let _ = tx.send(WorkerEvent::HistoryLoaded(hist));
        });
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
                        let _ = config::store_token(&acc_id, tok);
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
                    self.log(LogLevel::Error, err);
                }
                WorkerEvent::ReposLoaded(repos) => {
                    self.busy = false;
                    self.repos = repos;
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
                WorkerEvent::DiffLoaded { path: _, content } => {
                    self.diff_text = content;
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

    fn run_sync_op(&mut self, op: &'static str) {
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
                "fetch" => git_engine::fetch_all(&dir, log_tx),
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

    fn trigger_push(&mut self, dry_run: bool) {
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

    fn execute_palette_cmd(&mut self, cmd: PaletteCommand) {
        match cmd {
            PaletteCommand::OpenFolder => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.load_dropped_path(dir);
                }
            }
            PaletteCommand::OpenFiles => {
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    if !files.is_empty() {
                        if let Ok((tmp, root)) = scanner::stage_individual_files(&files) {
                            self._temp_dir = Some(tmp);
                            self.project_label = format!("{} files", files.len());
                            self.project_dir = Some(root);
                            self.rescan_project();
                        }
                    }
                }
            }
            PaletteCommand::OpenZip => {
                if let Some(zp) = rfd::FileDialog::new().add_filter("ZIP", &["zip"]).pick_file() {
                    self.load_dropped_path(zp);
                }
            }
            PaletteCommand::DryRun => self.trigger_push(true),
            PaletteCommand::PushNow => self.trigger_push(false),
            PaletteCommand::Fetch => self.run_sync_op("fetch"),
            PaletteCommand::PullRebase => self.run_sync_op("pull"),
            PaletteCommand::StashPush => self.run_sync_op("stash"),
            PaletteCommand::StashPop => self.run_sync_op("pop"),
            PaletteCommand::ToggleConsole => self.console_open = !self.console_open,
            PaletteCommand::ToggleTheme => {
                self.cfg.theme = match self.cfg.theme {
                    ThemeMode::FrostedDark => ThemeMode::FrostedLight,
                    ThemeMode::FrostedLight => ThemeMode::FrostedDark,
                };
                let _ = config::save_config(&self.cfg);
            }
            PaletteCommand::OpenHistory => {
                self.active_tab = CenterTab::History;
                self.refresh_history();
            }
            PaletteCommand::OpenSettings => self.settings_open = true,
            PaletteCommand::OpenReleases => self.active_tab = CenterTab::ReleasesAndPr,
            PaletteCommand::OpenAdmin => self.active_tab = CenterTab::RepoAdmin,
        }
    }
}

impl eframe::App for GitPushApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();

        // Global Ctrl+K shortcut for Command Palette
        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::K)) {
            self.palette_open = !self.palette_open;
        }

        // Drag-and-drop folder, files, or .zip support
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if let Some(first) = dropped.into_iter().next() {
            self.load_dropped_path(first);
        }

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
        if top_act.open_palette {
            self.palette_open = true;
        }
        if top_act.open_folder {
            self.execute_palette_cmd(PaletteCommand::OpenFolder);
        }
        if top_act.open_files {
            self.execute_palette_cmd(PaletteCommand::OpenFiles);
        }
        if top_act.open_zip {
            self.execute_palette_cmd(PaletteCommand::OpenZip);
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

        // VS Code-style Activity Bar
        let prev_view = self.active_sidebar;
        let act = activity_bar::show(ctx, &mut self.active_sidebar, &palette);
        if act.open_settings {
            self.settings_open = true;
        }
        if act.toggle_palette {
            self.palette_open = !self.palette_open;
        }
        if prev_view != self.active_sidebar {
            match self.active_sidebar {
                SidebarView::Explorer => self.active_tab = CenterTab::Preview,
                SidebarView::SourceControl => self.active_tab = CenterTab::Diff,
                SidebarView::Releases => self.active_tab = CenterTab::ReleasesAndPr,
                SidebarView::Admin => self.active_tab = CenterTab::RepoAdmin,
            }
        }

        let selected_count = self.files.iter().filter(|f| f.selected).count();
        let total_bytes: u64 = self.files.iter().filter(|f| f.selected).map(|f| f.size_bytes).sum();
        let secret_warnings = self.files.iter().filter(|f| f.secret_warning.is_some()).count();

        console_drawer::show(
            ctx,
            &mut self.console_open,
            &mut self.logs,
            &self.target_branch,
            selected_count,
            total_bytes,
            secret_warnings,
            &palette,
        );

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
        if let Some(tpl) = exp_act.generate_gitignore {
            if let Some(dir) = &self.project_dir {
                match git_engine::write_gitignore(dir, tpl) {
                    Ok(()) => {
                        self.log(LogLevel::Success, format!(".gitignore ({tpl}) created"));
                        self.rescan_project();
                    }
                    Err(e) => self.log(LogLevel::Error, format!("{e}")),
                }
            }
        }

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
            self.busy,
            &palette,
        );
        if push_act.auto_commit_msg {
            self.commit_message = theme::suggest_commit_message(&self.files);
        }
        if push_act.fetch {
            self.run_sync_op("fetch");
        }
        if push_act.pull_rebase {
            self.run_sync_op("pull");
        }
        if push_act.stash_push {
            self.run_sync_op("stash");
        }
        if push_act.stash_pop {
            self.run_sync_op("pop");
        }
        if push_act.run_dry_run {
            self.trigger_push(true);
        }
        if push_act.run_push {
            self.trigger_push(false);
        }
        if push_act.save_profile {
            let prof_name = self.target_branch.trim().to_string();
            self.cfg.profiles.push(PushProfile {
                name: prof_name.clone(),
                remote: self.remote_name.trim().to_string(),
                target_branch: prof_name.clone(),
                push_mode: self.push_mode.clone(),
                auto_create_pr: self.push_mode == PushMode::NewBranchWithPr,
                create_tag: !self.optional_tag.trim().is_empty(),
                ignore_patterns: vec![".env".into(), "node_modules/".into(), "target/".into()],
            });
            self.cfg.active_profile_index = self.cfg.profiles.len() - 1;
            let _ = config::save_config(&self.cfg);
            self.log(LogLevel::Success, format!("Saved profile '{prof_name}'"));
        }

        let selected_file = self.selected_file_idx.and_then(|i| self.files.get(i));
        let selected_repo_ref = self.selected_repo.and_then(|i| self.repos.get(i));

        let center_act = center_panel::show(
            ctx,
            self.active_tab,
            selected_file,
            &self.preview_text,
            &self.diff_text,
            &self.history_text,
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
        if center_act.refresh_history {
            self.refresh_history();
        }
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

        if let Some(cmd) = command_palette::show(ctx, &mut self.palette_open, &mut self.palette_query, &palette) {
            self.execute_palette_cmd(cmd);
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
            self.token_status = "Verifying...".to_string();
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
            let _ = config::save_config(&self.cfg);
            self.log(LogLevel::Success, "Saved");
        }
        if set_act.disconnect_account {
            if let Some(acc_id) = self.cfg.default_account_id.take() {
                let _ = config::delete_token(&acc_id);
            }
            self.cfg.accounts.clear();
            self.active_token = None;
            self.repos.clear();
            self.selected_repo = None;
            self.token_status = "Disconnected".to_string();
            let _ = config::save_config(&self.cfg);
        }

        if self.busy {
            ctx.request_repaint();
        }
    }
}
