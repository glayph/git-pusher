//! Productive egui 0.29 UI: toolbar, searchable repo picker, file & patch explorer,
//! color-coded diff/patch viewer, context-aware push panel, keyboard shortcuts, and live log.
use crate::app::GitPushApp;
use crate::core::patch::{PatchApplyMethod, PatchChangeType, PatchTarget};
use crate::core::{git_engine, github_api};
use crate::models::{CenterTab, FileFilter, FileStatus, LogLevel, PushMode, ThemeMode, WorkerEvent};
use crate::ui::{editor, explorer, repo_control, terminal};
use eframe::egui::{self, Button, Color32, RichText, Rounding, ScrollArea, Stroke, TextEdit};

const ACCENT: Color32 = Color32::from_rgb(56, 139, 253);
const ACCENT_GREEN: Color32 = Color32::from_rgb(46, 160, 67);
const COLOR_ADD: Color32 = Color32::from_rgb(63, 185, 80);
const COLOR_MOD: Color32 = Color32::from_rgb(210, 153, 34);
const COLOR_DEL: Color32 = Color32::from_rgb(248, 81, 73);
const COLOR_NEW: Color32 = Color32::from_rgb(88, 166, 255);

fn card_bg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(30, 35, 42)
    } else {
        Color32::from_rgb(240, 243, 246)
    }
}

fn card_stroke(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(48, 54, 61)
    } else {
        Color32::from_rgb(208, 215, 222)
    }
}

fn muted_fg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(139, 148, 158)
    } else {
        Color32::from_rgb(87, 96, 106)
    }
}

fn brand_fg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::WHITE
    } else {
        Color32::from_rgb(24, 30, 38)
    }
}

fn add_bg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgba_unmultiplied(46, 160, 67, 30)
    } else {
        Color32::from_rgba_unmultiplied(46, 160, 67, 38)
    }
}

fn del_bg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgba_unmultiplied(248, 81, 73, 30)
    } else {
        Color32::from_rgba_unmultiplied(248, 81, 73, 34)
    }
}

fn warn_bg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgba_unmultiplied(210, 153, 34, 34)
    } else {
        Color32::from_rgba_unmultiplied(210, 153, 34, 42)
    }
}

fn hunk_fg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(121, 192, 255)
    } else {
        Color32::from_rgb(9, 105, 218)
    }
}

fn hunk_bg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgba_unmultiplied(56, 139, 253, 24)
    } else {
        Color32::from_rgba_unmultiplied(9, 105, 218, 22)
    }
}

fn selected_card_bg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(38, 62, 92)
    } else {
        Color32::from_rgb(218, 233, 255)
    }
}

fn add_fg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        COLOR_ADD
    } else {
        Color32::from_rgb(26, 127, 55)
    }
}

fn del_fg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        COLOR_DEL
    } else {
        Color32::from_rgb(207, 34, 46)
    }
}

fn mod_fg(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        COLOR_MOD
    } else {
        Color32::from_rgb(154, 103, 0)
    }
}

fn format_size(b: u64) -> String {
    match b {
        0..=1023 => format!("{b} B"),
        1024..=1_048_575 => format!("{:.1} KB", b as f64 / 1024.0),
        _ => format!("{:.1} MB", b as f64 / 1_048_576.0),
    }
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(RichText::new(label).small().color(muted_fg(ui)));
    ui.add(TextEdit::singleline(value).hint_text(hint).desired_width(f32::INFINITY));
}

fn status_color(ui: &egui::Ui, status: FileStatus) -> Color32 {
    match status {
        FileStatus::Added => add_fg(ui),
        FileStatus::Modified => mod_fg(ui),
        FileStatus::Deleted => del_fg(ui),
        FileStatus::Untracked => COLOR_NEW,
        FileStatus::Ignored => muted_fg(ui),
        FileStatus::Unchanged => Color32::from_rgb(110, 118, 129),
    }
}

fn patch_change_color(ui: &egui::Ui, change: PatchChangeType) -> Color32 {
    match change {
        PatchChangeType::Added => add_fg(ui),
        PatchChangeType::Modified => mod_fg(ui),
        PatchChangeType::Deleted => del_fg(ui),
        PatchChangeType::Renamed => COLOR_NEW,
    }
}

fn render_diff_lines(ui: &mut egui::Ui, content: &str, max_lines: usize) {
    let header_fg = if ui.visuals().dark_mode {
        Color32::from_rgb(201, 209, 217)
    } else {
        Color32::from_rgb(36, 41, 47)
    };
    let context_fg = if ui.visuals().dark_mode {
        Color32::from_rgb(190, 198, 208)
    } else {
        Color32::from_rgb(36, 41, 47)
    };
    let fg_hunk = hunk_fg(ui);
    let fg_add = add_fg(ui);
    let fg_del = del_fg(ui);
    let bg_hunk = hunk_bg(ui);
    let bg_add = add_bg(ui);
    let bg_del = del_bg(ui);

    for line in content.lines().take(max_lines) {
        let mut text = RichText::new(line).monospace().size(12.5);
        let bg = if line.starts_with("+++ ") || line.starts_with("--- ") || line.starts_with("diff --git ") || line.starts_with("index ") {
            text = text.strong().color(header_fg);
            None
        } else if line.starts_with("@@ ") {
            text = text.color(fg_hunk);
            Some(bg_hunk)
        } else if line.starts_with('+') {
            text = text.color(fg_add);
            Some(bg_add)
        } else if line.starts_with('-') {
            text = text.color(fg_del);
            Some(bg_del)
        } else {
            text = text.color(context_fg);
            None
        };

        if let Some(fill) = bg {
            egui::Frame::none().fill(fill).inner_margin(egui::Margin::symmetric(4.0, 0.5)).show(ui, |ui| {
                ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
            });
        } else {
            ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
        }
    }
}

fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let mut visuals = match mode {
        ThemeMode::Dark => egui::Visuals::dark(),
        ThemeMode::Light => egui::Visuals::light(),
    };
    visuals.window_rounding = Rounding::same(8.0);
    visuals.widgets.noninteractive.rounding = Rounding::same(5.0);
    visuals.widgets.inactive.rounding = Rounding::same(5.0);
    visuals.widgets.hovered.rounding = Rounding::same(5.0);
    visuals.widgets.active.rounding = Rounding::same(5.0);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    if mode == ThemeMode::Dark {
        visuals.panel_fill = Color32::from_rgb(22, 27, 34);
        visuals.window_fill = Color32::from_rgb(26, 31, 39);
        visuals.extreme_bg_color = Color32::from_rgb(13, 17, 23);
    } else {
        visuals.panel_fill = Color32::from_rgb(250, 251, 252);
        visuals.window_fill = Color32::from_rgb(255, 255, 255);
        visuals.extreme_bg_color = Color32::from_rgb(246, 248, 250);
    }
    ctx.set_visuals(visuals);

    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
    });
}

impl eframe::App for GitPushApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_theme != Some(self.cfg.theme_mode) {
            apply_theme(ctx, self.cfg.theme_mode);
            self.applied_theme = Some(self.cfg.theme_mode);
        }

        self.poll_events();
        self.poll_fs_watcher();
        // Background threads do not wake the UI by themselves.
        ctx.request_repaint_after(std::time::Duration::from_millis(150));

        // Handle drag & drop (patches load into Patch tab without discarding local project).
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        self.open_files(dropped);

        self.handle_shortcuts(ctx);

        let top_bottom_frame = egui::Frame::side_top_panel(&ctx.style())
            .inner_margin(egui::Margin::symmetric(10.0, 6.0));
        let side_frame = egui::Frame::side_top_panel(&ctx.style())
            .inner_margin(egui::Margin::symmetric(10.0, 8.0));
        let center_frame = egui::Frame::central_panel(&ctx.style())
            .inner_margin(egui::Margin::symmetric(12.0, 8.0));

        egui::TopBottomPanel::top("toolbar")
            .frame(top_bottom_frame)
            .show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("log")
            .resizable(self.console_open)
            .frame(top_bottom_frame)
            .show(ctx, |ui| self.log_view(ui));
        egui::SidePanel::left("files")
            .default_width(280.0)
            .width_range(230.0..=440.0)
            .frame(side_frame)
            .show(ctx, |ui| self.file_list(ui));
        egui::SidePanel::right("push")
            .resizable(true)
            .default_width(295.0)
            .width_range(255.0..=400.0)
            .frame(side_frame)
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.push_form(ui));
            });
        egui::CentralPanel::default()
            .frame(center_frame)
            .show(ctx, |ui| self.content(ui));
        self.settings_window(ctx);
        if let Some(action) = terminal::render_command_palette(ctx, &mut self.terminal_state) {
            self.handle_palette_action(action);
        }
    }
}

impl GitPushApp {
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::K)) {
            self.terminal_state.palette_open = !self.terminal_state.palette_open;
            if self.terminal_state.palette_open {
                self.terminal_state.palette_query.clear();
            }
            return;
        }
        if ctx.wants_keyboard_input() {
            let push_hotkey = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
            if push_hotkey && !self.busy {
                self.trigger_active_push(false);
            }
            return;
        }

        let (open_folder, open_patch, rescan, toggle_log, push_hotkey, dry_run_hotkey) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            (
                cmd && !shift && i.key_pressed(egui::Key::O),
                cmd && shift && i.key_pressed(egui::Key::P),
                cmd && !shift && i.key_pressed(egui::Key::R),
                cmd && !shift && i.key_pressed(egui::Key::L),
                cmd && !shift && i.key_pressed(egui::Key::Enter),
                cmd && shift && i.key_pressed(egui::Key::D),
            )
        });

        if open_folder {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                self.load_dropped_path(dir);
            }
        }
        if open_patch {
            if let Some(files) = rfd::FileDialog::new()
                .add_filter("Patch / Diff", &["patch", "diff"])
                .pick_files()
            {
                self.load_patch_files(files);
            }
        }
        if rescan {
            self.rescan_project();
        }
        if toggle_log {
            self.console_open = !self.console_open;
        }
        if push_hotkey && !self.busy {
            self.trigger_active_push(false);
        }
        if dry_run_hotkey && !self.busy {
            self.trigger_active_push(true);
        }
    }

    fn is_patch_mode(&self) -> bool {
        self.active_tab == CenterTab::Patch && !self.loaded_patches.is_empty()
    }

    fn trigger_active_push(&mut self, dry_run: bool) {
        if self.is_patch_mode() {
            self.trigger_patch_push(dry_run, false);
        } else {
            self.trigger_push(dry_run);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("GitPush Studio").strong().color(brand_fg(ui)));
            ui.separator();

            if ui
                .button("Folder")
                .on_hover_text("Open local folder or git repo (Ctrl+O)")
                .clicked()
            {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.load_dropped_path(dir);
                }
            }
            if !self.cfg.recent_projects.is_empty() {
                let mut open_recent: Option<String> = None;
                ui.menu_button("Recent", |ui| {
                    for item in &self.cfg.recent_projects {
                        let short = std::path::Path::new(item)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| item.clone());
                        if ui.button(short).on_hover_text(item).clicked() {
                            open_recent = Some(item.clone());
                            ui.close_menu();
                        }
                    }
                });
                if let Some(path) = open_recent {
                    self.load_dropped_path(std::path::PathBuf::from(path));
                }
            }
            if ui
                .button("Files / ZIP")
                .on_hover_text("Open individual files or a .zip archive")
                .clicked()
            {
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    self.open_files(files);
                }
            }
            let patch_btn = if self.loaded_patches.is_empty() {
                Button::new("Patch (.patch/.diff)")
            } else {
                Button::new(
                    RichText::new(format!("Patch ({})", self.loaded_patches.len()))
                        .color(Color32::WHITE),
                )
                .fill(Color32::from_rgb(38, 79, 120))
            };
            if ui
                .add(patch_btn)
                .on_hover_text("Load one or more .patch/.diff files to apply & push (Ctrl+Shift+P)")
                .clicked()
            {
                if let Some(files) = rfd::FileDialog::new()
                    .add_filter("Patch / Diff", &["patch", "diff"])
                    .pick_files()
                {
                    self.load_patch_files(files);
                }
            }

            ui.separator();

            // Searchable repository picker.
            let current = self.selected_repo().map(|r| r.full_name.clone());
            let mut picked = None;
            egui::ComboBox::from_id_salt("repo")
                .width(240.0)
                .selected_text(current.as_deref().unwrap_or("Select repository"))
                .show_ui(ui, |ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.repo_search)
                            .hint_text("Filter repositories...")
                            .desired_width(220.0),
                    );
                    ui.separator();
                    let needle = self.repo_search.trim().to_lowercase();
                    ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        let mut shown = 0usize;
                        for (i, r) in self.repos.iter().enumerate() {
                            if !needle.is_empty() && !r.full_name.to_lowercase().contains(&needle) {
                                continue;
                            }
                            shown += 1;
                            let label = if r.private {
                                format!("{}  [private]", r.full_name)
                            } else {
                                r.full_name.clone()
                            };
                            if ui.selectable_label(self.selected_repo == Some(i), label).clicked() {
                                picked = Some(i);
                            }
                        }
                        if shown == 0 {
                            ui.weak("No matching repositories.");
                        }
                    });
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
                self.load_remote_tree();
                if self.active_tab == CenterTab::RepoControl {
                    self.load_repo_settings();
                    self.load_workflow_runs();
                }
            }

            if ui.button("Refresh").on_hover_text("Reload GitHub repositories").clicked() {
                self.spawn_api(|t| Ok(WorkerEvent::ReposLoaded(github_api::list_repos(t)?)));
            }

            ui.separator();

            if ui.button("⌘K").on_hover_text("Open Command Palette (Ctrl+K)").clicked() {
                self.terminal_state.palette_open = true;
                self.terminal_state.palette_query.clear();
            }
            let theme_label = match self.cfg.theme_mode {
                ThemeMode::Dark => "Light",
                ThemeMode::Light => "Dark",
            };
            if ui.button(theme_label).on_hover_text("Toggle Dark / Light theme").clicked() {
                self.toggle_theme();
            }

            ui.separator();
            if !self.cfg.accounts.is_empty() {
                let active_label = self
                    .active_account()
                    .map(|a| format!("@{}", a.username))
                    .unwrap_or_else(|| "Select account".to_string());
                let mut switch_to: Option<String> = None;
                let mut add_new = false;
                egui::ComboBox::from_id_salt("account_switcher")
                    .width(145.0)
                    .selected_text(active_label)
                    .show_ui(ui, |ui| {
                        for acc in &self.cfg.accounts {
                            let is_active = self.active_account_id.as_deref() == Some(acc.id.as_str());
                            let label = format!("@{}", acc.username);
                            if ui.selectable_label(is_active, label).clicked() && !is_active {
                                switch_to = Some(acc.id.clone());
                            }
                        }
                        ui.separator();
                        if ui.button("+ Add account...").clicked() {
                            add_new = true;
                        }
                    });
                if let Some(id) = switch_to {
                    self.switch_account(&id);
                }
                if add_new {
                    self.settings_open = true;
                }
            }

            let settings_label = if self.active_token.is_none() {
                "Connect GitHub"
            } else {
                "Settings"
            };
            let settings_btn = if self.active_token.is_none() {
                Button::new(RichText::new(settings_label).color(Color32::WHITE))
                    .fill(Color32::from_rgb(138, 90, 20))
            } else {
                Button::new(settings_label)
            };
            if ui.add(settings_btn).clicked() {
                self.settings_open = true;
            }
            if self.busy {
                ui.spinner();
            }
        });
    }

    fn log_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui
                .button(if self.console_open { "Hide log" } else { "Show log" })
                .on_hover_text("Toggle log drawer (Ctrl+L)")
                .clicked()
            {
                self.console_open = !self.console_open;
            }
            if self.console_open {
                if ui.button("Copy log").clicked() {
                    let all = self
                        .logs
                        .iter()
                        .map(|e| format!("{}  {}", e.timestamp.format("%H:%M:%S"), e.message))
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.ctx().copy_text(all);
                }
                if ui.button("Clear").clicked() {
                    self.logs.clear();
                }
            }
            if let Some(url) = self.last_url.clone() {
                if ui.button("Copy last URL").on_hover_text(&url).clicked() {
                    ui.ctx().copy_text(url);
                }
            }
            if let Some(last) = self.logs.last() {
                let first_line = last.message.lines().next().unwrap_or("");
                let color = match last.level {
                    LogLevel::Error => del_fg(ui),
                    LogLevel::Warning => mod_fg(ui),
                    LogLevel::Success => add_fg(ui),
                    _ => muted_fg(ui),
                };
                ui.add(egui::Label::new(RichText::new(first_line).color(color)).truncate());
            }
        });
        if self.console_open {
            ui.add_space(4.0);
            if let Some(cmd) = terminal::render_terminal_bar(
                ui,
                &mut self.terminal_state,
                &self.cfg.command_history,
                self.busy,
                self.project_dir.is_some(),
            ) {
                self.run_terminal_command(cmd);
            }
            ScrollArea::vertical()
                .auto_shrink([false; 2])
                .max_height(170.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for e in &self.logs {
                        let text = RichText::new(format!("{}  {}", e.timestamp.format("%H:%M:%S"), e.message))
                            .monospace()
                            .size(12.0);
                        ui.label(match e.level {
                            LogLevel::Error => text.color(del_fg(ui)),
                            LogLevel::Warning => text.color(mod_fg(ui)),
                            LogLevel::Success => text.color(add_fg(ui)),
                            LogLevel::Command => text.color(hunk_fg(ui)),
                            LogLevel::Info => text,
                        });
                    }
                });
        }
    }

    fn file_list(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);

        // Loaded patches quick card when patches are present.
        if !self.loaded_patches.is_empty() {
            let patch_card_fill = card_bg(ui);
            egui::Frame::none()
                .fill(patch_card_fill)
                .rounding(Rounding::same(6.0))
                .stroke(Stroke::new(1.0, ACCENT))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("Patches ({})", self.loaded_patches.len()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Clear").clicked() {
                                self.clear_patches();
                            }
                        });
                    });
                    ui.add_space(2.0);
                    let mut clicked_patch = None;
                    let warn_col = mod_fg(ui);
                    for (idx, p) in self.loaded_patches.iter().enumerate() {
                        let is_sel = self.active_tab == CenterTab::Patch && self.selected_patch_idx == Some(idx);
                        let label = format!(
                            "{}  (+{} / -{})",
                            p.file_name, p.total_additions, p.total_deletions
                        );
                        let mut text = RichText::new(label).small();
                        if p.secret_warning.is_some() {
                            text = text.color(warn_col);
                        }
                        if ui.add(Button::new(text).selected(is_sel).wrap_mode(egui::TextWrapMode::Extend)).clicked() {
                            clicked_patch = Some(idx);
                        }
                    }
                    if let Some(i) = clicked_patch {
                        self.selected_patch_idx = Some(i);
                        self.active_tab = CenterTab::Patch;
                    }
                });
            ui.add_space(6.0);
        }

        // Local / Remote IDE Explorer toolbar (+File, +Folder, Rename, Delete)
        let has_local = self.project_dir.is_some();
        let has_remote = self.selected_repo().is_some();
        if let Some(action) = explorer::render_explorer_toolbar(
            ui,
            &mut self.explorer_state,
            has_local,
            has_remote,
        ) {
            self.handle_explorer_action(action);
        }
        if self.explorer_state.show_remote_tree && has_remote {
            ui.add(
                TextEdit::singleline(&mut self.file_search)
                    .hint_text("Filter remote files...")
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                if ui.small_button("Reload tree").clicked() {
                    self.load_remote_tree();
                }
                ui.weak(format!("{} items", self.remote_tree.len()));
            });
            ui.separator();
            ScrollArea::vertical()
                .id_salt("remote_tree_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some(action) = explorer::render_remote_tree(
                        ui,
                        &self.remote_tree,
                        &self.file_search,
                        &mut self.explorer_state,
                    ) {
                        self.handle_explorer_action(action);
                    }
                });
            return;
        }

        // Project header + quick stats.
        ui.horizontal(|ui| {
            ui.strong(if self.project_dir.is_some() {
                self.project_label.as_str()
            } else {
                "No project"
            });
            if !self.files.is_empty() {
                let changed = self
                    .files
                    .iter()
                    .filter(|f| !matches!(f.status, FileStatus::Unchanged | FileStatus::Ignored))
                    .count();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(format!("{changed} changed"));
                });
            }
        });

        ui.add(
            TextEdit::singleline(&mut self.file_search)
                .hint_text("Search files...")
                .desired_width(f32::INFINITY),
        );

        // Filter pills.
        let warn_count = self
            .files
            .iter()
            .filter(|f| f.secret_warning.is_some() || f.large_file_warning)
            .count();
        ui.horizontal_wrapped(|ui| {
            for filter in [
                FileFilter::All,
                FileFilter::Changed,
                FileFilter::Selected,
                FileFilter::Warnings,
            ] {
                let label = if filter == FileFilter::Warnings && warn_count > 0 {
                    format!("Warn ({warn_count})")
                } else {
                    filter.label().to_string()
                };
                ui.selectable_value(&mut self.file_filter, filter, label);
            }
        });

        let mut template = None;
        ui.horizontal_wrapped(|ui| {
            // "All" never picks ignored, secret or oversized files.
            if ui.small_button("Sel all").on_hover_text("Select all safe files").clicked() {
                for f in &mut self.files {
                    f.selected = f.status != FileStatus::Ignored
                        && f.secret_warning.is_none()
                        && !f.large_file_warning;
                }
            }
            if ui.small_button("Sel changed").on_hover_text("Select only added/modified/deleted/untracked").clicked() {
                for f in &mut self.files {
                    f.selected = !matches!(f.status, FileStatus::Unchanged | FileStatus::Ignored)
                        && f.secret_warning.is_none()
                        && !f.large_file_warning;
                }
            }
            if ui.small_button("None").clicked() {
                self.files.iter_mut().for_each(|f| f.selected = false);
            }
            if ui.small_button("Rescan").on_hover_text("Rescan project (Ctrl+R)").clicked() {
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
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.weak("Drop a folder, ZIP, files,");
                ui.weak("or a .patch / .diff file here.");
            });
            return;
        }

        let needle = self.file_search.trim().to_lowercase();
        let active_filter = self.file_filter;
        let visible: Vec<usize> = (0..self.files.len())
            .filter(|&i| {
                let f = &self.files[i];
                if !needle.is_empty() && !f.rel_path.to_lowercase().contains(&needle) {
                    return false;
                }
                match active_filter {
                    FileFilter::All => true,
                    FileFilter::Changed => !matches!(f.status, FileStatus::Unchanged | FileStatus::Ignored),
                    FileFilter::Selected => f.selected,
                    FileFilter::Warnings => f.secret_warning.is_some() || f.large_file_warning,
                }
            })
            .collect();

        if visible.is_empty() {
            ui.weak("No files match the current filter.");
            return;
        }

        let mut clicked = None;
        let row = ui.spacing().interact_size.y;
        ScrollArea::both().auto_shrink([false; 2]).show_rows(ui, row, visible.len(), |ui, range| {
            let warn_col = mod_fg(ui);
            let muted_col = muted_fg(ui);
            for &i in &visible[range] {
                let selected = self.selected_file_idx == Some(i);
                let badge_col = status_color(ui, self.files[i].status);
                let f = &mut self.files[i];
                ui.horizontal(|ui| {
                    ui.checkbox(&mut f.selected, "");
                    ui.label(
                        RichText::new(f.status.badge())
                            .monospace()
                            .strong()
                            .color(badge_col),
                    );
                    let mut name = RichText::new(&f.rel_path);
                    if f.secret_warning.is_some() || f.large_file_warning {
                        name = name.color(warn_col);
                    } else if f.status == FileStatus::Ignored {
                        name = name.color(muted_col);
                    }
                    let hint = f
                        .secret_warning
                        .clone()
                        .or_else(|| {
                            if f.large_file_warning {
                                Some(format!("Large file ({}) — exceeds GitHub 100 MB limit", format_size(f.size_bytes)))
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| format_size(f.size_bytes));
                    let button = Button::new(name)
                        .selected(selected)
                        .wrap_mode(egui::TextWrapMode::Extend);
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
        let patch_mode = self.is_patch_mode();
        ui.horizontal(|ui| {
            ui.heading(
                RichText::new(if patch_mode { "Push Patch" } else { "Push Files" })
                    .color(brand_fg(ui)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Save profile").clicked() {
                    self.save_profile();
                }
            });
        });

        let mut chosen = None;
        egui::ComboBox::from_id_salt("profile")
            .width(ui.available_width() - 8.0)
            .selected_text(
                self.cfg
                    .profiles
                    .get(self.cfg.active_profile_index)
                    .map_or("Profile", |p| p.name.as_str()),
            )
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

        field(ui, "Remote", &mut self.remote_name, "origin");
        field(ui, "Branch", &mut self.target_branch, "main");
        ui.horizontal_wrapped(|ui| {
            if self.branches.len() > 1 {
                ui.menu_button("Pick branch", |ui| {
                    ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for b in &self.branches {
                            if ui.button(b).clicked() {
                                self.target_branch = b.clone();
                                ui.close_menu();
                            }
                        }
                    });
                });
            }
            if self.push_mode == PushMode::NewBranchWithPr && ui.small_button("Auto branch").clicked() {
                let slug = if patch_mode { "patch" } else { "update" };
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M");
                self.target_branch = format!("{slug}/{stamp}");
            }
        });

        ui.label(RichText::new("Mode").small().color(muted_fg(ui)));
        egui::ComboBox::from_id_salt("mode")
            .width(ui.available_width() - 8.0)
            .selected_text(self.push_mode.label())
            .show_ui(ui, |ui| {
                for m in [
                    PushMode::DirectPush,
                    PushMode::NewBranchWithPr,
                    PushMode::ForceWithLease,
                    PushMode::ForcePush,
                ] {
                    let label = m.label();
                    ui.selectable_value(&mut self.push_mode, m, label);
                }
            });

        // Patch-specific options panel.
        if patch_mode {
            ui.add_space(4.0);
            let fill = card_bg(ui);
            let stroke_col = card_stroke(ui);
            let muted = muted_fg(ui);
            egui::Frame::none()
                .fill(fill)
                .stroke(Stroke::new(1.0, stroke_col))
                .rounding(Rounding::same(6.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.label(RichText::new("Patch Options").strong().small());
                    ui.label(RichText::new("Target").small().color(muted));
                    egui::ComboBox::from_id_salt("patch_target")
                        .width(ui.available_width() - 4.0)
                        .selected_text(self.patch_target.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.patch_target,
                                PatchTarget::RemoteClone,
                                PatchTarget::RemoteClone.label(),
                            );
                            let has_local = self
                                .project_dir
                                .as_ref()
                                .is_some_and(|d| git_engine::is_git_repo(d));
                            if has_local {
                                ui.selectable_value(
                                    &mut self.patch_target,
                                    PatchTarget::LocalProject,
                                    PatchTarget::LocalProject.label(),
                                );
                            }
                        });

                    ui.label(RichText::new("Apply method").small().color(muted));
                    egui::ComboBox::from_id_salt("patch_method")
                        .width(ui.available_width() - 4.0)
                        .selected_text(self.patch_apply_method.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.patch_apply_method,
                                PatchApplyMethod::ApplyAndCommit,
                                PatchApplyMethod::ApplyAndCommit.label(),
                            );
                            ui.selectable_value(
                                &mut self.patch_apply_method,
                                PatchApplyMethod::GitAm,
                                PatchApplyMethod::GitAm.label(),
                            );
                        });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Strip:").small().color(muted));
                        for p in [0u8, 1, 2, 3] {
                            ui.selectable_value(&mut self.patch_strip_level, p, format!("-p{p}"));
                        }
                    });
                    ui.checkbox(&mut self.patch_three_way, "3-way merge fallback (--3way)");
                    ui.checkbox(&mut self.patch_ignore_ws, "Ignore whitespace");
                    if self.patch_apply_method == PatchApplyMethod::ApplyAndCommit {
                        ui.checkbox(&mut self.patch_reverse, "Reverse patch (-R)");
                    }
                });
        }

        ui.add_space(4.0);
        // Commit message + conventional commit chips.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Commit message").small().color(muted_fg(ui)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Suggest").clicked() {
                    self.suggest_commit_message();
                }
            });
        });
        ui.add(
            TextEdit::singleline(&mut self.commit_message)
                .hint_text("feat: describe your change")
                .desired_width(f32::INFINITY),
        );
        ui.horizontal_wrapped(|ui| {
            for prefix in ["feat", "fix", "chore", "refactor", "docs"] {
                if ui.small_button(prefix).clicked() {
                    self.apply_commit_prefix(prefix);
                }
            }
        });

        ui.label(RichText::new("Description (optional)").small().color(muted_fg(ui)));
        ui.add(
            TextEdit::multiline(&mut self.commit_description)
                .desired_rows(3)
                .hint_text("Additional commit context...")
                .desired_width(f32::INFINITY),
        );
        field(ui, "Tag (optional)", &mut self.optional_tag, "v1.0.0");
        if !patch_mode || self.patch_apply_method == PatchApplyMethod::ApplyAndCommit {
            ui.checkbox(&mut self.amend, "Amend last commit (needs force)");
        }

        ui.separator();

        let btn_height = 28.0;
        let disabled_fill = if ui.visuals().dark_mode {
            Color32::from_rgb(55, 62, 71)
        } else {
            Color32::from_rgb(160, 168, 178)
        };

        if patch_mode {
            let total_adds: usize = self.loaded_patches.iter().map(|p| p.total_additions).sum();
            let total_dels: usize = self.loaded_patches.iter().map(|p| p.total_deletions).sum();
            let total_files: usize = self.loaded_patches.iter().map(|p| p.files.len()).sum();
            let has_secret = self.loaded_patches.iter().any(|p| p.secret_warning.is_some());

            ui.horizontal(|ui| {
                ui.label(format!("{} patch(es), {total_files} file(s)", self.loaded_patches.len()));
                ui.label(RichText::new(format!("+{total_adds}")).color(add_fg(ui)).small());
                ui.label(RichText::new(format!("-{total_dels}")).color(del_fg(ui)).small());
            });
            if has_secret {
                let w_bg = warn_bg(ui);
                let w_fg = mod_fg(ui);
                egui::Frame::none()
                    .fill(w_bg)
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new("Warning: possible secret detected in patch lines").color(w_fg).small());
                    });
            }

            let needs_msg = self.patch_apply_method == PatchApplyMethod::ApplyAndCommit;
            let has_repo = self.selected_repo().is_some();
            let has_token = self.active_token.is_some();
            let has_msg = !self.commit_message.trim().is_empty();
            let ready = !self.busy && has_repo && has_token && (!needs_msg || has_msg);

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let push_btn = Button::new(RichText::new("Push patch").strong().color(Color32::WHITE))
                    .fill(if ready { ACCENT_GREEN } else { disabled_fill })
                    .min_size(egui::vec2(104.0, btn_height));
                if ui.add_enabled(ready, push_btn).on_hover_text("Apply & push (Ctrl+Enter)").clicked() {
                    self.trigger_patch_push(false, false);
                }
                let check_btn = Button::new("Check")
                    .min_size(egui::vec2(76.0, btn_height));
                if ui
                    .add_enabled(ready, check_btn)
                    .on_hover_text("Dry run with git apply --check (Ctrl+Shift+D)")
                    .clicked()
                {
                    self.trigger_patch_push(true, false);
                }
            });

            let has_local_git = self
                .project_dir
                .as_ref()
                .is_some_and(|d| git_engine::is_git_repo(d));
            if has_local_git {
                if ui
                    .add_enabled(!self.busy, Button::new("Apply to local repo only"))
                    .on_hover_text("Apply patch to the loaded local project without pushing")
                    .clicked()
                {
                    self.trigger_patch_push(false, true);
                }
            }

            if !ready && !self.busy {
                let mut missing = Vec::new();
                if !has_token {
                    missing.push("GitHub token");
                }
                if !has_repo {
                    missing.push("repository");
                }
                if needs_msg && !has_msg {
                    missing.push("commit message");
                }
                ui.weak(format!("Missing: {}", missing.join(", ")));
            }
        } else {
            let selected_sizes: Vec<u64> = self
                .files
                .iter()
                .filter(|f| f.selected)
                .map(|f| f.size_bytes)
                .collect();
            let warn_selected = self
                .files
                .iter()
                .filter(|f| f.selected && (f.secret_warning.is_some() || f.large_file_warning))
                .count();

            ui.label(format!(
                "{} file(s), {}",
                selected_sizes.len(),
                format_size(selected_sizes.iter().sum())
            ));
            if warn_selected > 0 {
                let w_bg = warn_bg(ui);
                let w_fg = mod_fg(ui);
                egui::Frame::none()
                    .fill(w_bg)
                    .rounding(Rounding::same(5.0))
                    .inner_margin(egui::Margin::same(6.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{warn_selected} selected file(s) have warnings"))
                                .color(w_fg)
                                .small(),
                        );
                    });
            }

            let has_repo = self.selected_repo().is_some();
            let has_files = !selected_sizes.is_empty();
            let has_msg = !self.commit_message.trim().is_empty();
            let has_token = self.active_token.is_some();
            let ready = !self.busy && has_files && has_msg && has_repo && has_token;

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let push_btn = Button::new(RichText::new("Push").strong().color(Color32::WHITE))
                    .fill(if ready { ACCENT_GREEN } else { disabled_fill })
                    .min_size(egui::vec2(96.0, btn_height));
                if ui.add_enabled(ready, push_btn).on_hover_text("Commit & push (Ctrl+Enter)").clicked() {
                    self.trigger_push(false);
                }
                let dry_btn = Button::new("Dry run")
                    .min_size(egui::vec2(80.0, btn_height));
                if ui
                    .add_enabled(ready, dry_btn)
                    .on_hover_text("Verify access & branch without modifying (Ctrl+Shift+D)")
                    .clicked()
                {
                    self.trigger_push(true);
                }
            });

            if !ready && !self.busy {
                let mut missing = Vec::new();
                if !has_token {
                    missing.push("GitHub token");
                }
                if !has_repo {
                    missing.push("repository");
                }
                if !has_files {
                    missing.push("selected files");
                }
                if !has_msg {
                    missing.push("commit message");
                }
                ui.weak(format!("Missing: {}", missing.join(", ")));
            }
        }

        ui.separator();
        ui.label(RichText::new("Local Sync").small().color(muted_fg(ui)));
        ui.add_enabled_ui(!self.busy && self.project_dir.is_some(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, op) in [
                    ("Fetch", "fetch"),
                    ("Pull", "pull"),
                    ("Stash", "stash"),
                    ("Pop stash", "pop"),
                ] {
                    if ui.button(label).clicked() {
                        self.run_sync_op(op);
                    }
                }
            });
        });

        ui.add_space(8.0);
        ui.label(
            RichText::new("Ctrl+Enter Push · Ctrl+O Folder\nCtrl+Shift+P Patch · Ctrl+R Rescan · Ctrl+L Log")
                .small()
                .color(muted_fg(ui)),
        );
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let patch_tab_label = if self.loaded_patches.is_empty() {
                "Patch".to_string()
            } else {
                format!("Patch ({})", self.loaded_patches.len())
            };
            let editor_label = if self.editor_tabs.is_empty() {
                "Editor".to_string()
            } else {
                format!("Editor ({})", self.editor_tabs.len())
            };
            let prev_tab = self.active_tab;
            for (tab, label) in [
                (CenterTab::Editor, editor_label),
                (CenterTab::Preview, "Preview".to_string()),
                (CenterTab::Diff, "Diff".to_string()),
                (CenterTab::Patch, patch_tab_label),
                (CenterTab::History, "History".to_string()),
                (CenterTab::RepoControl, "Repo Control".to_string()),
                (CenterTab::Release, "PR & Release".to_string()),
                (CenterTab::NewRepo, "New repo".to_string()),
            ] {
                ui.selectable_value(&mut self.active_tab, tab, label);
            }
            if self.active_tab == CenterTab::RepoControl && prev_tab != CenterTab::RepoControl {
                self.load_repo_settings();
                self.load_workflow_runs();
                self.refresh_local_branches();
            }
        });
        ui.add_space(2.0);
        ui.separator();
        ui.add_space(2.0);
        let has_repo = self.selected_repo().map(|r| r.full_name.clone());

        match self.active_tab {
            CenterTab::Editor => {
                if let Some(action) = editor::render_editor(
                    ui,
                    &mut self.editor_tabs,
                    &mut self.active_editor_idx,
                    &mut self.editor_ui,
                ) {
                    self.handle_editor_action(action);
                }
            }
            CenterTab::RepoControl => {
                let has_local_git = self
                    .project_dir
                    .as_ref()
                    .is_some_and(|d| git_engine::is_git_repo(d));
                if let Some(action) = repo_control::render_repo_control(
                    ui,
                    &mut self.repo_control_state,
                    has_repo.is_some(),
                    has_local_git,
                    &self.local_branches,
                    &self.stashes,
                    &self.workflow_runs,
                    self.busy,
                ) {
                    self.handle_repo_control_action(action);
                }
            }
            CenterTab::Patch => self.patch_tab(ui),
            CenterTab::History => self.history_tab(ui),
            _ => {
                ScrollArea::both()
                    .id_salt(self.active_tab as u8)
                    .auto_shrink([false; 2])
                    .show(ui, |ui| match self.active_tab {
                        CenterTab::Preview => {
                            if self.selected_file_idx.is_none() {
                                ui.add_space(12.0);
                                ui.weak("Open a project or drop files to preview contents.");
                            } else {
                                if let Some(idx) = self.selected_file_idx {
                                    if let Some((rel_path, size_bytes)) = self
                                        .files
                                        .get(idx)
                                        .map(|f| (f.rel_path.clone(), f.size_bytes))
                                    {
                                        ui.horizontal(|ui| {
                                            ui.strong(&rel_path);
                                            ui.weak(format_size(size_bytes));
                                            if ui.small_button("Edit").on_hover_text("Open in IDE Editor tab").clicked() {
                                                self.open_local_file_in_editor(idx);
                                            }
                                            if ui.small_button("Copy").clicked() {
                                                ui.ctx().copy_text(self.preview_text.clone());
                                            }
                                        });
                                        ui.separator();
                                    }
                                }
                                let mut text = self.preview_text.as_str();
                                ui.add(
                                    TextEdit::multiline(&mut text)
                                        .code_editor()
                                        .desired_width(f32::INFINITY),
                                );
                            }
                        }
                        CenterTab::Diff => {
                            ui.horizontal(|ui| {
                                if self.project_dir.is_some() {
                                    if ui.button("Export repo diff as .patch").clicked() {
                                        self.export_diff_patch();
                                    }
                                }
                                if !self.diff_text.is_empty() && ui.button("Copy diff").clicked() {
                                    ui.ctx().copy_text(self.diff_text.clone());
                                }
                            });
                            ui.separator();
                            if self.diff_text.is_empty() {
                                ui.weak("No diff for the selected file. New and unchanged files have none.");
                            } else {
                                render_diff_lines(ui, &self.diff_text, 4000);
                            }
                        }
                        CenterTab::History => {}
                        CenterTab::Release => {
                            ui.heading(RichText::new("Pull Request").color(brand_fg(ui)));
                            ui.label(format!("Head branch: {}", self.target_branch));
                            field(ui, "Base branch", &mut self.pr_base, "main");
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Title").small().color(muted_fg(ui)));
                                if !self.commit_message.trim().is_empty() && ui.small_button("Use commit msg").clicked() {
                                    self.pr_title = self.commit_message.trim().to_string();
                                }
                            });
                            ui.add(TextEdit::singleline(&mut self.pr_title).desired_width(f32::INFINITY));
                            ui.label(RichText::new("Body").small().color(muted_fg(ui)));
                            ui.add(TextEdit::multiline(&mut self.pr_body).desired_rows(4).desired_width(f32::INFINITY));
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
                                    github_api::create_pull_request(t, &repo, &title, &head, &base, &body)
                                        .map(WorkerEvent::PrCreated)
                                });
                                self.console_open = true;
                            }
                            ui.separator();
                            ui.heading(RichText::new("Release").color(brand_fg(ui)));
                            field(ui, "Tag (e.g. v0.1.0)", &mut self.rel_tag, "v0.1.0");
                            field(ui, "Name", &mut self.rel_name, "Release v0.1.0");
                            ui.label(RichText::new("Notes").small().color(muted_fg(ui)));
                            ui.add(TextEdit::multiline(&mut self.rel_notes).desired_rows(4).desired_width(f32::INFINITY));
                            let ok = !self.busy && has_repo.is_some() && !self.rel_tag.trim().is_empty();
                            if ui.add_enabled(ok, Button::new("Publish release")).clicked() {
                                let (repo, tag, name, notes) = (
                                    has_repo.clone().unwrap_or_default(),
                                    self.rel_tag.clone(),
                                    self.rel_name.clone(),
                                    self.rel_notes.clone(),
                                );
                                self.spawn_api(move |t| {
                                    github_api::create_release(t, &repo, &tag, &name, &notes)
                                        .map(WorkerEvent::ReleaseCreated)
                                });
                                self.console_open = true;
                            }
                        }
                        CenterTab::NewRepo => {
                            ui.heading(RichText::new("Create GitHub Repository").color(brand_fg(ui)));
                            field(ui, "Name", &mut self.new_repo_name, "my-new-repo");
                            field(ui, "Description", &mut self.new_repo_desc, "Optional description");
                            ui.checkbox(&mut self.new_repo_private, "Private repository");
                            let ok = !self.busy && !self.new_repo_name.trim().is_empty();
                            if ui.add_enabled(ok, Button::new("Create repository")).clicked() {
                                let (name, desc, private) = (
                                    self.new_repo_name.clone(),
                                    self.new_repo_desc.clone(),
                                    self.new_repo_private,
                                );
                                self.spawn_api(move |t| {
                                    github_api::create_repo(t, &name, &desc, private)
                                        .map(WorkerEvent::RepoCreated)
                                });
                                self.console_open = true;
                            }
                        }
                        CenterTab::Editor | CenterTab::RepoControl | CenterTab::Patch => {}
                    });
            }
        }
    }

    fn patch_tab(&mut self, ui: &mut egui::Ui) {
        if self.loaded_patches.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.heading(RichText::new("Patch File Pusher").color(brand_fg(ui)));
                ui.add_space(4.0);
                ui.weak("Load one or more .patch or .diff files (including git format-patch mbox files).");
                ui.weak("Apply them directly to a GitHub repository (via temp shallow clone) or your local repo.");
                ui.add_space(10.0);
                if ui
                    .add(Button::new(RichText::new("Open .patch / .diff file").strong().color(Color32::WHITE)).fill(ACCENT))
                    .clicked()
                {
                    if let Some(files) = rfd::FileDialog::new()
                        .add_filter("Patch / Diff", &["patch", "diff"])
                        .pick_files()
                    {
                        self.load_patch_files(files);
                    }
                }
            });
            return;
        }

        let idx = self
            .selected_patch_idx
            .unwrap_or(0)
            .min(self.loaded_patches.len().saturating_sub(1));
        self.selected_patch_idx = Some(idx);

        // Header actions & patch selector.
        let mut add_more = false;
        let mut clear = false;
        let mut copy_raw: Option<String> = None;
        let mut use_subject = false;
        ui.horizontal_wrapped(|ui| {
            if self.loaded_patches.len() > 1 {
                egui::ComboBox::from_id_salt("patch_sel")
                    .selected_text(&self.loaded_patches[idx].file_name)
                    .show_ui(ui, |ui| {
                        for (i, p) in self.loaded_patches.iter().enumerate() {
                            ui.selectable_value(&mut self.selected_patch_idx, Some(i), &p.file_name);
                        }
                    });
            } else {
                ui.strong(&self.loaded_patches[idx].file_name);
            }

            let kind = if self.loaded_patches[idx].is_mbox {
                format!("format-patch ({} commit)", self.loaded_patches[idx].commit_count)
            } else {
                "unified diff".to_string()
            };
            ui.label(RichText::new(kind).small().color(hunk_fg(ui)));
            ui.label(RichText::new(format!("+{}", self.loaded_patches[idx].total_additions)).color(add_fg(ui)));
            ui.label(RichText::new(format!("-{}", self.loaded_patches[idx].total_deletions)).color(del_fg(ui)));
            ui.weak(format_size(self.loaded_patches[idx].size_bytes));

            if ui.small_button("Use subject as msg").clicked() {
                use_subject = true;
            }
            if ui.small_button("Copy patch").clicked() {
                copy_raw = Some(self.loaded_patches[idx].raw_content.clone());
            }
            if ui.small_button("Open another").clicked() {
                add_more = true;
            }
            if ui.small_button("Clear").clicked() {
                clear = true;
            }
        });

        if use_subject {
            let p = &self.loaded_patches[idx];
            self.commit_message = p.suggested_commit_message();
            if let Some(desc) = &p.description {
                self.commit_description = desc.clone();
            }
        }
        if let Some(raw) = copy_raw {
            ui.ctx().copy_text(raw);
        }
        if clear {
            self.clear_patches();
            return;
        }
        if add_more {
            if let Some(files) = rfd::FileDialog::new()
                .add_filter("Patch / Diff", &["patch", "diff"])
                .pick_files()
            {
                self.load_patch_files(files);
                return;
            }
        }

        let patch = &self.loaded_patches[idx];

        // Conflict diagnostics banner (populated automatically if git apply / am fails)
        if !self.patch_conflicts.is_empty() {
            ui.add_space(4.0);
            let conflict_bg = del_bg(ui);
            let conflict_fg = del_fg(ui);
            egui::Frame::none()
                .fill(conflict_bg)
                .rounding(Rounding::same(6.0))
                .stroke(Stroke::new(1.0, conflict_fg))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("{} conflict(s) detected on last apply:", self.patch_conflicts.len()))
                            .strong()
                            .color(conflict_fg),
                    );
                    for c in &self.patch_conflicts {
                        let loc = match c.line {
                            Some(line) => format!("{}:{line}", c.file),
                            None => c.file.clone(),
                        };
                        ui.label(RichText::new(format!("• {loc} — {}", c.message)).small());
                    }
                });
        }

        // Metadata card.
        if patch.subject.is_some() || patch.author.is_some() || patch.secret_warning.is_some() {
            ui.add_space(4.0);
            let fill = card_bg(ui);
            let stroke_col = card_stroke(ui);
            let muted = muted_fg(ui);
            let warn_col = mod_fg(ui);
            egui::Frame::none()
                .fill(fill)
                .stroke(Stroke::new(1.0, stroke_col))
                .rounding(Rounding::same(6.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    if let Some(ref subj) = patch.subject {
                        ui.label(RichText::new(format!("Subject: {subj}")).strong());
                    }
                    if let Some(ref auth) = patch.author {
                        ui.label(RichText::new(format!("Author: {auth}")).small().color(muted));
                    }
                    if let Some(ref warn) = patch.secret_warning {
                        ui.label(RichText::new(format!("Security warning: {warn}")).color(warn_col).small());
                    }
                });
        }

        // Touched files summary.
        if !patch.files.is_empty() {
            ui.add_space(4.0);
            let fg_add = add_fg(ui);
            let fg_del = del_fg(ui);
            egui::CollapsingHeader::new(format!("Affected files ({})", patch.files.len()))
                .default_open(patch.files.len() <= 8)
                .show(ui, |ui| {
                    for f in &patch.files {
                        let badge_col = patch_change_color(ui, f.change_type);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(f.change_type.badge())
                                    .monospace()
                                    .strong()
                                    .color(badge_col),
                            );
                            ui.monospace(&f.path);
                            ui.label(RichText::new(format!("+{}", f.additions)).color(fg_add).small());
                            ui.label(RichText::new(format!("-{}", f.deletions)).color(fg_del).small());
                        });
                    }
                });
        }

        ui.separator();
        ScrollArea::both()
            .id_salt("patch_diff_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                render_diff_lines(ui, &patch.raw_content, 5000);
            });
    }

    fn history_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Reload").on_hover_text("Reload commit history").clicked() {
                self.refresh_history();
            }
            if !self.commits.is_empty() {
                ui.weak(format!("{} recent commit(s)", self.commits.len()));
            }
        });
        ui.separator();

        if self.commits.is_empty() {
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                ui.weak("No commits found. Open a git repository with commit history.");
            });
            return;
        }

        let total_w = ui.available_width();
        let list_w = (total_w * 0.36).clamp(190.0, 330.0);
        let mut clicked_commit: Option<usize> = None;
        let mut export_target: Option<(String, String)> = None;
        let mut load_patch_target: Option<(String, String)> = None;
        let mut copy_text_val: Option<String> = None;

        ui.horizontal_top(|ui| {
            // Left column: clickable commit list
            ui.allocate_ui_with_layout(
                egui::vec2(list_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    let sel_bg = selected_card_bg(ui);
                    let base_bg = card_bg(ui);
                    let base_stroke = card_stroke(ui);
                    let fg_hunk = hunk_fg(ui);
                    let fg_muted = muted_fg(ui);
                    ScrollArea::vertical()
                        .id_salt("commits_list_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (i, c) in self.commits.iter().enumerate() {
                                let is_sel = self.selected_commit_idx == Some(i);
                                let fill = if is_sel { sel_bg } else { base_bg };
                                let stroke = if is_sel {
                                    Stroke::new(1.0, ACCENT)
                                } else {
                                    Stroke::new(1.0, base_stroke)
                                };
                                let frame_resp = egui::Frame::none()
                                    .fill(fill)
                                    .rounding(Rounding::same(5.0))
                                    .stroke(stroke)
                                    .inner_margin(egui::Margin::same(8.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&c.short_sha)
                                                    .monospace()
                                                    .small()
                                                    .color(fg_hunk),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(RichText::new(&c.date).small().color(fg_muted));
                                                },
                                            );
                                        });
                                        ui.add(
                                            egui::Label::new(RichText::new(&c.subject).strong().small())
                                                .truncate(),
                                        );
                                        ui.label(RichText::new(&c.author).small().color(fg_muted));
                                    });
                                let resp = frame_resp.response.interact(egui::Sense::click());
                                if resp.hovered() && !is_sel {
                                    ui.painter().rect_stroke(
                                        frame_resp.response.rect,
                                        Rounding::same(5.0),
                                        Stroke::new(1.0, ACCENT),
                                    );
                                }
                                if resp.clicked() {
                                    clicked_commit = Some(i);
                                }
                                ui.add_space(5.0);
                            }
                        });
                },
            );

            ui.separator();

            // Right column: selected commit detail & patch export
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ui.available_height()),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    let Some(sel_idx) = self.selected_commit_idx else {
                        ui.weak("Select a commit to inspect its files and diff.");
                        return;
                    };
                    let Some(commit) = self.commits.get(sel_idx) else {
                        return;
                    };

                    let fg_hunk = hunk_fg(ui);
                    let fg_muted = muted_fg(ui);
                    let detail_fill = card_bg(ui);
                    let detail_stroke = card_stroke(ui);

                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&commit.short_sha).monospace().strong().color(fg_hunk));
                        if ui
                            .add(
                                Button::new(RichText::new("Export as .patch").strong().color(Color32::WHITE))
                                    .fill(ACCENT),
                            )
                            .on_hover_text("Save this commit as a git format-patch file")
                            .clicked()
                        {
                            export_target = Some((commit.full_sha.clone(), commit.short_sha.clone()));
                        }
                        if ui
                            .button("Load in Patch tab")
                            .on_hover_text("Open this commit as a patch ready to apply/push elsewhere")
                            .clicked()
                        {
                            load_patch_target = Some((commit.full_sha.clone(), commit.short_sha.clone()));
                        }
                        if ui.small_button("Copy SHA").clicked() {
                            copy_text_val = Some(commit.full_sha.clone());
                        }
                    });

                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(detail_fill)
                        .stroke(Stroke::new(1.0, detail_stroke))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&commit.subject).strong());
                            ui.label(
                                RichText::new(format!("{} <{}>  ·  {}", commit.author, commit.email, commit.date))
                                    .small()
                                    .color(fg_muted),
                            );
                            if let Some(ref detail) = self.commit_detail {
                                let extra_body = detail
                                    .body
                                    .lines()
                                    .skip(1)
                                    .collect::<Vec<_>>()
                                    .join("\n")
                                    .trim()
                                    .to_string();
                                if !extra_body.is_empty() {
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(extra_body).small());
                                }
                            }
                        });

                    if self.commit_detail_loading {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.weak("Loading commit details...");
                        });
                        return;
                    }

                    if let Some(ref detail) = self.commit_detail {
                        if !detail.files.is_empty() {
                            let fg_add = add_fg(ui);
                            let fg_del = del_fg(ui);
                            let fg_mod = mod_fg(ui);
                            ui.add_space(4.0);
                            egui::CollapsingHeader::new(format!("Changed files ({})", detail.files.len()))
                                .default_open(detail.files.len() <= 8)
                                .show(ui, |ui| {
                                    for (badge, path) in &detail.files {
                                        let color = match badge.chars().next() {
                                            Some('A') => fg_add,
                                            Some('D') => fg_del,
                                            Some('R') => COLOR_NEW,
                                            _ => fg_mod,
                                        };
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(badge).monospace().strong().color(color));
                                            ui.monospace(path);
                                        });
                                    }
                                });
                        }

                        ui.separator();
                        ScrollArea::both()
                            .id_salt("commit_diff_scroll")
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                if detail.diff.trim().is_empty() {
                                    ui.weak("No diff content for this commit.");
                                } else {
                                    render_diff_lines(ui, &detail.diff, 4000);
                                }
                            });
                    }
                },
            );
        });

        if let Some(val) = copy_text_val {
            ui.ctx().copy_text(val);
        }
        if let Some(idx) = clicked_commit {
            self.select_commit(idx);
        }
        if let Some((sha, short_sha)) = export_target {
            self.export_commit_as_patch(&sha, &short_sha);
        }
        if let Some((sha, short_sha)) = load_patch_target {
            self.load_commit_into_patch_tab(&sha, &short_sha);
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.settings_open;
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if !self.cfg.accounts.is_empty() {
                    ui.label(RichText::new("Connected Accounts").strong().small());
                    let mut switch_id: Option<String> = None;
                    let mut remove_id: Option<String> = None;
                    let fill = card_bg(ui);
                    let inactive_stroke = card_stroke(ui);
                    let fg_add = add_fg(ui);
                    for acc in &self.cfg.accounts {
                        let is_active = self.active_account_id.as_deref() == Some(acc.id.as_str());
                        egui::Frame::none()
                            .fill(fill)
                            .rounding(Rounding::same(5.0))
                            .stroke(if is_active {
                                Stroke::new(1.0, ACCENT)
                            } else {
                                Stroke::new(1.0, inactive_stroke)
                            })
                            .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("@{}", acc.username)).strong());
                                    if is_active {
                                        ui.label(RichText::new("Active").small().color(fg_add));
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("Remove").clicked() {
                                            remove_id = Some(acc.id.clone());
                                        }
                                        if !is_active && ui.small_button("Switch").clicked() {
                                            switch_id = Some(acc.id.clone());
                                        }
                                    });
                                });
                            });
                        ui.add_space(3.0);
                    }
                    if let Some(id) = switch_id {
                        self.switch_account(&id);
                    }
                    if let Some(id) = remove_id {
                        self.remove_account(&id);
                    }
                    ui.add_space(6.0);
                    ui.separator();
                }

                ui.label(RichText::new("Add / Update GitHub Account (OS Keychain)").small().color(muted_fg(ui)));
                ui.add(
                    TextEdit::singleline(&mut self.token_input)
                        .password(true)
                        .hint_text("ghp_... or github_pat_...")
                        .desired_width(f32::INFINITY),
                );
                ui.horizontal(|ui| {
                    let ok = !self.busy && !self.token_input.trim().is_empty();
                    if ui.add_enabled(ok, Button::new("Add / Connect")).clicked() {
                        self.connect();
                    }
                    if !self.cfg.accounts.is_empty() && ui.button("Disconnect active").clicked() {
                        self.disconnect();
                    }
                });
                ui.label(&self.token_status);
                ui.separator();
                field(ui, "Author name", &mut self.cfg.default_author_name, "Optional override");
                field(ui, "Author email", &mut self.cfg.default_author_email, "Optional override");
                field(ui, "Default branch", &mut self.cfg.default_branch, "main");
                ui.checkbox(&mut self.cfg.flatten_zip_root, "Remove single top folder in ZIP");
                ui.checkbox(&mut self.cfg.scan_secrets_before_push, "Scan files & patches for secrets");
                ui.add_space(4.0);
                if ui.button("Save").clicked() {
                    self.save();
                }
            });
        self.settings_open = open;
    }
}
