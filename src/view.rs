//! Plain egui UI: toolbar, file list, push panel, content tabs, log.
use crate::app::GitPushApp;
use crate::core::{git_engine, github_api};
use crate::models::{CenterTab, FileStatus, LogLevel, PushMode, WorkerEvent};
use eframe::egui::{self, Button, Color32, RichText, ScrollArea, TextEdit};

fn size(b: u64) -> String {
    match b {
        0..=1023 => format!("{b} B"),
        1024..=1_048_575 => format!("{:.1} KB", b as f64 / 1024.0),
        _ => format!("{:.1} MB", b as f64 / 1_048_576.0),
    }
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.label(label);
    ui.add(TextEdit::singleline(value).desired_width(f32::INFINITY));
}

impl eframe::App for GitPushApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        // Background threads do not wake the UI by themselves.
        ctx.request_repaint_after(std::time::Duration::from_millis(150));

        let dropped = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        self.open_files(dropped);

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("log")
            .resizable(self.console_open)
            .show(ctx, |ui| self.log_view(ui));
        egui::SidePanel::left("files")
            .default_width(260.0)
            .width_range(200.0..=420.0)
            .show(ctx, |ui| self.file_list(ui));
        egui::SidePanel::right("push")
            .resizable(false)
            .exact_width(260.0)
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.push_form(ui));
            });
        egui::CentralPanel::default().show(ctx, |ui| self.content(ui));
        self.settings_window(ctx);
    }
}

impl GitPushApp {
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open folder").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.load_dropped_path(dir);
                }
            }
            if ui.button("Open files / ZIP").clicked() {
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    self.open_files(files);
                }
            }
            ui.separator();

            let current = self.selected_repo().map(|r| r.full_name.clone());
            let mut picked = None;
            egui::ComboBox::from_id_salt("repo")
                .width(220.0)
                .selected_text(current.as_deref().unwrap_or("Select repository"))
                .show_ui(ui, |ui| {
                    for (i, r) in self.repos.iter().enumerate() {
                        let label = if r.private { format!("{} (private)", r.full_name) } else { r.full_name.clone() };
                        if ui.selectable_label(self.selected_repo == Some(i), label).clicked() {
                            picked = Some(i);
                        }
                    }
                });
            if let Some(i) = picked {
                self.selected_repo = picked;
                let repo = self.repos[i].clone();
                self.pr_base = repo.default_branch.clone();
                self.target_branch = repo.default_branch.clone();
                self.branches = vec![repo.default_branch];
                let was_busy = self.busy;
                self.spawn_api(move |t| Ok(WorkerEvent::BranchesLoaded(github_api::list_branches(t, &repo.full_name)?)));
                self.busy = was_busy;
            }
            if ui.button("Refresh").clicked() {
                self.spawn_api(|t| Ok(WorkerEvent::ReposLoaded(github_api::list_repos(t)?)));
            }
            ui.separator();
            let account = self.cfg.accounts.first().map(|a| format!("@{}", a.username));
            if ui.button(format!("Settings {}", account.unwrap_or_else(|| "(not connected)".into()))).clicked() {
                self.settings_open = true;
            }
            if self.busy {
                ui.spinner();
            }
        });
        ui.add_space(4.0);
    }

    fn log_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(if self.console_open { "Hide log" } else { "Show log" }).clicked() {
                self.console_open = !self.console_open;
            }
            if self.console_open && ui.button("Clear").clicked() {
                self.logs.clear();
            }
            if let Some(last) = self.logs.last() {
                ui.add(egui::Label::new(last.message.lines().next().unwrap_or("")).truncate());
            }
        });
        if self.console_open {
            ScrollArea::vertical()
                .auto_shrink([false; 2])
                .max_height(160.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for e in &self.logs {
                        let text = RichText::new(format!("{}  {}", e.timestamp.format("%H:%M:%S"), e.message)).monospace();
                        ui.label(match e.level {
                            LogLevel::Error => text.color(ui.visuals().error_fg_color),
                            LogLevel::Warning => text.color(ui.visuals().warn_fg_color),
                            _ => text,
                        });
                    }
                });
        }
    }

    fn file_list(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.strong(if self.project_dir.is_some() { self.project_label.as_str() } else { "No project" });
        ui.add(TextEdit::singleline(&mut self.file_search).hint_text("Search files").desired_width(f32::INFINITY));
        let mut template = None;
        ui.horizontal_wrapped(|ui| {
            // "All" never picks ignored, secret or oversized files.
            if ui.button("All").clicked() {
                for f in &mut self.files {
                    f.selected = f.status != FileStatus::Ignored && f.secret_warning.is_none() && !f.large_file_warning;
                }
            }
            if ui.button("None").clicked() {
                self.files.iter_mut().for_each(|f| f.selected = false);
            }
            if ui.button("Rescan").clicked() {
                self.rescan_project();
            }
            ui.menu_button(".gitignore", |ui| {
                for t in ["rust", "node", "python", "general"] {
                    if ui.button(t).clicked() {
                        template = Some(t);
                        ui.close_menu();
                    }
                }
            });
        });
        if let (Some(t), Some(dir)) = (template, self.project_dir.clone()) {
            if dir.join(".gitignore").exists() {
                self.log(LogLevel::Warning, ".gitignore already exists, not overwritten");
            } else if let Err(e) = git_engine::write_gitignore(&dir, t) {
                self.log(LogLevel::Error, format!("{e:#}"));
            } else {
                self.rescan_project();
            }
        }
        ui.separator();
        if self.files.is_empty() {
            ui.label("Drop a folder, ZIP or files here.");
            return;
        }
        let filter = self.file_search.trim().to_lowercase();
        let visible: Vec<usize> = (0..self.files.len())
            .filter(|&i| self.files[i].rel_path.to_lowercase().contains(&filter))
            .collect();
        let mut clicked = None;
        let row = ui.spacing().interact_size.y;
        ScrollArea::both().auto_shrink([false; 2]).show_rows(ui, row, visible.len(), |ui, range| {
            for &i in &visible[range] {
                let selected = self.selected_file_idx == Some(i);
                let f = &mut self.files[i];
                ui.horizontal(|ui| {
                    ui.checkbox(&mut f.selected, "");
                    ui.monospace(f.status.badge());
                    let mut name = RichText::new(&f.rel_path);
                    if f.secret_warning.is_some() || f.large_file_warning {
                        name = name.color(ui.visuals().warn_fg_color);
                    } else if f.status == FileStatus::Ignored {
                        name = name.weak();
                    }
                    let hint = f.secret_warning.clone().unwrap_or_else(|| size(f.size_bytes));
                    let button = Button::new(name).selected(selected).wrap_mode(egui::TextWrapMode::Extend);
                    if ui.add(button).on_hover_text(hint).clicked() {
                        clicked = Some(i);
                    }
                });
            }
        });
        if clicked.is_some() {
            self.selected_file_idx = clicked;
            self.diff_text.clear();
            self.update_selected_file_views();
        }
    }

    fn push_form(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.heading("Push");
        let mut chosen = None;
        egui::ComboBox::from_id_salt("profile")
            .width(ui.available_width() - 8.0)
            .selected_text(self.cfg.profiles.get(self.cfg.active_profile_index).map_or("Profile", |p| p.name.as_str()))
            .show_ui(ui, |ui| {
                for (i, p) in self.cfg.profiles.iter().enumerate() {
                    if ui.selectable_label(self.cfg.active_profile_index == i, &p.name).clicked() {
                        chosen = Some((i, p.clone()));
                    }
                }
            });
        if let Some((i, p)) = chosen {
            self.cfg.active_profile_index = i;
            self.remote_name = p.remote;
            self.target_branch = p.target_branch;
            self.push_mode = p.push_mode;
        }
        field(ui, "Remote", &mut self.remote_name);
        field(ui, "Branch", &mut self.target_branch);
        if self.branches.len() > 1 {
            ui.menu_button("Choose existing branch", |ui| {
                ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    for b in &self.branches {
                        if ui.button(b).clicked() {
                            self.target_branch = b.clone();
                            ui.close_menu();
                        }
                    }
                });
            });
        }
        ui.label("Mode");
        egui::ComboBox::from_id_salt("mode")
            .width(ui.available_width() - 8.0)
            .selected_text(self.push_mode.label())
            .show_ui(ui, |ui| {
                for m in [PushMode::DirectPush, PushMode::NewBranchWithPr, PushMode::ForceWithLease, PushMode::ForcePush] {
                    let label = m.label();
                    ui.selectable_value(&mut self.push_mode, m, label);
                }
            });
        field(ui, "Commit message", &mut self.commit_message);
        if ui.button("Suggest message").clicked() {
            let n = self.files.iter().filter(|f| f.selected).count();
            self.commit_message = format!("chore: update {n} file(s)");
        }
        ui.label("Description (optional)");
        ui.add(TextEdit::multiline(&mut self.commit_description).desired_rows(3).desired_width(f32::INFINITY));
        field(ui, "Tag (optional)", &mut self.optional_tag);
        ui.checkbox(&mut self.amend, "Amend last commit (needs a force mode)");

        let selected: Vec<u64> = self.files.iter().filter(|f| f.selected).map(|f| f.size_bytes).collect();
        ui.separator();
        ui.label(format!("{} file(s), {}", selected.len(), size(selected.iter().sum())));
        let ready = !self.busy
            && !selected.is_empty()
            && !self.commit_message.trim().is_empty()
            && self.selected_repo().is_some();
        ui.horizontal(|ui| {
            if ui.add_enabled(ready, Button::new("Push")).clicked() {
                self.trigger_push(false);
            }
            if ui.add_enabled(ready, Button::new("Dry run")).clicked() {
                self.trigger_push(true);
            }
        });
        if !ready && !self.busy {
            ui.weak("Needs a repository, selected files and a commit message.");
        }
        ui.separator();
        ui.add_enabled_ui(!self.busy && self.project_dir.is_some(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, op) in [("Fetch", "fetch"), ("Pull", "pull"), ("Stash", "stash"), ("Pop stash", "pop")] {
                    if ui.button(label).clicked() {
                        self.run_sync_op(op);
                    }
                }
            });
        });
        if ui.button("Save profile").clicked() {
            self.save_profile();
        }
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in [
                (CenterTab::Preview, "Preview"),
                (CenterTab::Diff, "Diff"),
                (CenterTab::History, "History"),
                (CenterTab::Release, "PR & Release"),
                (CenterTab::NewRepo, "New repo"),
            ] {
                ui.selectable_value(&mut self.active_tab, tab, label);
            }
        });
        ui.separator();
        let has_repo = self.selected_repo().map(|r| r.full_name.clone());
        ScrollArea::both().id_salt(self.active_tab as u8).auto_shrink([false; 2]).show(ui, |ui| match self.active_tab {
            CenterTab::Preview => {
                if self.selected_file_idx.is_none() {
                    ui.label("Open a project to preview files.");
                } else {
                    let mut text = self.preview_text.as_str();
                    ui.add(TextEdit::multiline(&mut text).code_editor().desired_width(f32::INFINITY));
                }
            }
            CenterTab::Diff => {
                if self.diff_text.is_empty() {
                    ui.label("No diff. New files and unchanged files have none.");
                }
                for line in self.diff_text.lines().take(3000) {
                    let text = RichText::new(line).monospace();
                    ui.label(match line.chars().next() {
                        Some('+') => text.color(Color32::from_rgb(40, 160, 70)),
                        Some('-') => text.color(Color32::from_rgb(210, 70, 70)),
                        _ => text,
                    });
                }
            }
            CenterTab::History => {
                if ui.button("Reload").clicked() {
                    self.refresh_history();
                }
                ui.monospace(&self.history_text);
            }
            CenterTab::Release => {
                ui.heading("Pull request");
                ui.label(format!("From branch: {}", self.target_branch));
                field(ui, "Into branch", &mut self.pr_base);
                field(ui, "Title", &mut self.pr_title);
                field(ui, "Body", &mut self.pr_body);
                let ok = !self.busy && has_repo.is_some() && !self.pr_title.trim().is_empty();
                if ui.add_enabled(ok, Button::new("Create pull request")).clicked() {
                    let (repo, title, head, base, body) = (
                        has_repo.clone().unwrap_or_default(),
                        self.pr_title.trim().to_string(),
                        self.target_branch.trim().to_string(),
                        self.pr_base.trim().to_string(),
                        self.pr_body.clone(),
                    );
                    self.spawn_api(move |t| {
                        github_api::create_pull_request(t, &repo, &title, &head, &base, &body).map(WorkerEvent::PrCreated)
                    });
                    self.console_open = true;
                }
                ui.separator();
                ui.heading("Release");
                field(ui, "Tag (e.g. v0.1.0)", &mut self.rel_tag);
                field(ui, "Name", &mut self.rel_name);
                field(ui, "Notes", &mut self.rel_notes);
                let ok = !self.busy && has_repo.is_some() && !self.rel_tag.trim().is_empty();
                if ui.add_enabled(ok, Button::new("Publish release")).clicked() {
                    let (repo, tag, name, notes) = (
                        has_repo.clone().unwrap_or_default(),
                        self.rel_tag.clone(),
                        self.rel_name.clone(),
                        self.rel_notes.clone(),
                    );
                    self.spawn_api(move |t| {
                        github_api::create_release(t, &repo, &tag, &name, &notes).map(WorkerEvent::ReleaseCreated)
                    });
                    self.console_open = true;
                }
            }
            CenterTab::NewRepo => {
                field(ui, "Name", &mut self.new_repo_name);
                field(ui, "Description", &mut self.new_repo_desc);
                ui.checkbox(&mut self.new_repo_private, "Private");
                let ok = !self.busy && !self.new_repo_name.trim().is_empty();
                if ui.add_enabled(ok, Button::new("Create repository")).clicked() {
                    let (name, desc, private) = (self.new_repo_name.clone(), self.new_repo_desc.clone(), self.new_repo_private);
                    self.spawn_api(move |t| github_api::create_repo(t, &name, &desc, private).map(WorkerEvent::RepoCreated));
                    self.console_open = true;
                }
            }
        });
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.settings_open;
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("GitHub token");
                ui.add(TextEdit::singleline(&mut self.token_input).password(true).desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    let ok = !self.busy && !self.token_input.trim().is_empty();
                    if ui.add_enabled(ok, Button::new("Connect")).clicked() {
                        self.connect();
                    }
                    if !self.cfg.accounts.is_empty() && ui.button("Disconnect").clicked() {
                        self.disconnect();
                    }
                });
                ui.label(&self.token_status);
                ui.separator();
                field(ui, "Author name", &mut self.cfg.default_author_name);
                field(ui, "Author email", &mut self.cfg.default_author_email);
                field(ui, "Default branch", &mut self.cfg.default_branch);
                ui.checkbox(&mut self.cfg.flatten_zip_root, "Remove the single top folder in a ZIP");
                ui.checkbox(&mut self.cfg.scan_secrets_before_push, "Scan for secrets (applies on rescan)");
                if ui.button("Save").clicked() {
                    self.save();
                }
            });
        self.settings_open = open;
    }
}
