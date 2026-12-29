//! Pure `eframe::egui` 0.29 Repo Control & Customize center tab module.
//!
//! Renders GitHub repository settings, local branch management, stash actions,
//! and recent GitHub Actions workflow runs inside a scrollable view.

use crate::models::{BranchInfo, RepoSettings, WorkflowRunInfo};
use eframe::egui::{self, Button, Color32, Frame, Margin, RichText, Rounding, ScrollArea, Stroke, TextEdit, TextWrapMode};

const COLOR_ACCENT: Color32 = Color32::from_rgb(56, 139, 253);
const COLOR_GREEN: Color32 = Color32::from_rgb(63, 185, 80);
const COLOR_AMBER: Color32 = Color32::from_rgb(210, 153, 34);
const COLOR_RED: Color32 = Color32::from_rgb(248, 81, 73);
const COLOR_MUTED: Color32 = Color32::from_rgb(139, 148, 158);
const BG_CARD: Color32 = Color32::from_rgb(30, 35, 42);
const BG_ROW_ALT: Color32 = Color32::from_rgb(25, 30, 37);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 54, 61);

/// Actions emitted by [`render_repo_control`] when the user interacts with a control.
#[derive(Debug, Clone)]
pub enum RepoControlAction {
    ReloadSettings,
    SaveSettings(RepoSettings),
    ReloadWorkflows,
    RerunWorkflow(u64),
    ReloadBranches,
    CreateBranch { name: String, checkout: bool },
    SwitchBranch(String),
    DeleteBranch { name: String, force: bool },
    RenameBranch { old_name: String, new_name: String },
    ApplyStash { stash_ref: String, pop: bool },
    DropStash(String),
    CopyUrl(String),
}

/// Persistent UI state for the Repo Control & Customize tab.
#[derive(Debug, Clone)]
pub struct RepoControlState {
    pub settings_draft: Option<RepoSettings>,
    pub topics_input: String,
    pub new_branch_name: String,
    pub new_branch_checkout: bool,
    pub rename_from: Option<String>,
    pub rename_to: String,
}

impl Default for RepoControlState {
    fn default() -> Self {
        Self {
            settings_draft: None,
            topics_input: String::new(),
            new_branch_name: String::new(),
            new_branch_checkout: true,
            rename_from: None,
            rename_to: String::new(),
        }
    }
}

fn section_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36);
    Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110)))
        .rounding(Rounding::same(4.0))
        .inner_margin(Margin::symmetric(6.0, 1.5))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).small().strong().color(color))
                    .wrap_mode(TextWrapMode::Extend),
            );
        });
}

fn parse_topics(input: &str) -> Vec<String> {
    input
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn workflow_badge_style(status: &str, conclusion: Option<&str>) -> (&'static str, Color32) {
    let key = conclusion.unwrap_or(status).to_ascii_lowercase();
    match key.as_str() {
        "success" => ("success", COLOR_GREEN),
        "failure" | "failed" => ("failure", COLOR_RED),
        "cancelled" | "canceled" => ("cancelled", COLOR_RED),
        "timed_out" => ("timed_out", COLOR_RED),
        "in_progress" => ("in_progress", COLOR_AMBER),
        "queued" => ("queued", COLOR_AMBER),
        "waiting" | "pending" | "requested" => ("queued", COLOR_AMBER),
        "skipped" | "neutral" => ("skipped", COLOR_MUTED),
        _ => {
            let status_lower = status.to_ascii_lowercase();
            match status_lower.as_str() {
                "in_progress" => ("in_progress", COLOR_AMBER),
                "queued" | "waiting" | "pending" | "requested" => ("queued", COLOR_AMBER),
                "completed" => ("completed", COLOR_MUTED),
                _ => ("unknown", COLOR_MUTED),
            }
        }
    }
}

fn stash_ref_from_entry(entry: &str) -> String {
    entry
        .split(':')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(entry.trim())
        .to_string()
}

/// Renders the Repo Control & Customize center tab.
#[allow(clippy::too_many_arguments)]
pub fn render_repo_control(
    ui: &mut egui::Ui,
    state: &mut RepoControlState,
    has_repo: bool,
    has_local_git: bool,
    branches: &[BranchInfo],
    stashes: &[String],
    workflows: &[WorkflowRunInfo],
    busy: bool,
) -> Option<RepoControlAction> {
    let mut action: Option<RepoControlAction> = None;

    ScrollArea::vertical()
        .id_salt("repo_control_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(6.0);

            if !has_repo && !has_local_git {
                section_card(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("No repository or local Git folder selected.")
                                .color(COLOR_MUTED),
                        );
                        ui.label(
                            RichText::new(
                                "Connect a GitHub repository or open a local Git folder to customize settings, manage branches, stashes, and Actions runs.",
                            )
                            .small()
                            .color(COLOR_MUTED),
                        );
                        ui.add_space(8.0);
                    });
                });
                return;
            }

            if has_repo {
                if let Some(a) = render_settings_section(ui, state, busy) {
                    action = Some(a);
                }
                ui.add_space(10.0);
            }

            if has_local_git {
                if let Some(a) = render_branches_section(ui, state, branches, busy) {
                    action = action.or(Some(a));
                }
                ui.add_space(10.0);

                if !stashes.is_empty() {
                    if let Some(a) = render_stashes_section(ui, stashes, busy) {
                        action = action.or(Some(a));
                    }
                    ui.add_space(10.0);
                }
            }

            if has_repo {
                if let Some(a) = render_workflows_section(ui, workflows, busy) {
                    action = action.or(Some(a));
                }
                ui.add_space(10.0);
            }
        });

    action
}

fn render_settings_section(
    ui: &mut egui::Ui,
    state: &mut RepoControlState,
    busy: bool,
) -> Option<RepoControlAction> {
    let mut action = None;

    section_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("GitHub Repository Settings").strong().size(14.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let save_enabled = !busy && state.settings_draft.is_some();
                if ui
                    .add_enabled(
                        save_enabled,
                        Button::new(RichText::new("Save to GitHub").color(Color32::WHITE))
                            .fill(COLOR_ACCENT)
                            .rounding(Rounding::same(5.0)),
                    )
                    .clicked()
                {
                    if let Some(draft) = state.settings_draft.as_mut() {
                        draft.topics = parse_topics(&state.topics_input);
                        action = Some(RepoControlAction::SaveSettings(draft.clone()));
                    }
                }

                if ui
                    .add_enabled(!busy, Button::new("Reload").rounding(Rounding::same(5.0)))
                    .clicked()
                {
                    action = Some(RepoControlAction::ReloadSettings);
                }
            });
        });

        ui.separator();

        if let Some(draft) = state.settings_draft.as_mut() {
            if !draft.full_name.is_empty() {
                ui.label(RichText::new(&draft.full_name).small().color(COLOR_MUTED));
                ui.add_space(2.0);
            }

            egui::Grid::new("repo_settings_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .min_col_width(110.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("Description").small().color(COLOR_MUTED));
                    ui.add(
                        TextEdit::singleline(&mut draft.description)
                            .hint_text("Short repository description")
                            .desired_width(f32::INFINITY),
                    );
                    ui.end_row();

                    ui.label(RichText::new("Homepage").small().color(COLOR_MUTED));
                    ui.add(
                        TextEdit::singleline(&mut draft.homepage)
                            .hint_text("https://example.com")
                            .desired_width(f32::INFINITY),
                    );
                    ui.end_row();

                    ui.label(RichText::new("Topics").small().color(COLOR_MUTED));
                    ui.add(
                        TextEdit::singleline(&mut state.topics_input)
                            .hint_text("rust, egui, git (comma-separated)")
                            .desired_width(f32::INFINITY),
                    );
                    ui.end_row();

                    ui.label(RichText::new("Default branch").small().color(COLOR_MUTED));
                    ui.add(
                        TextEdit::singleline(&mut draft.default_branch)
                            .hint_text("main")
                            .desired_width(200.0),
                    );
                    ui.end_row();
                });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut draft.private, "Private");
                ui.checkbox(&mut draft.has_issues, "Issues");
                ui.checkbox(&mut draft.has_wiki, "Wiki");
                ui.checkbox(&mut draft.has_projects, "Projects");
            });
        } else {
            ui.label(
                RichText::new("Settings not loaded yet. Click Reload to fetch from GitHub.")
                    .small()
                    .color(COLOR_MUTED),
            );
        }
    });

    action
}

fn render_branches_section(
    ui: &mut egui::Ui,
    state: &mut RepoControlState,
    branches: &[BranchInfo],
    busy: bool,
) -> Option<RepoControlAction> {
    let mut action = None;

    section_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Branch Manager").strong().size(14.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!busy, Button::new("Refresh").rounding(Rounding::same(5.0)))
                    .clicked()
                {
                    action = Some(RepoControlAction::ReloadBranches);
                }
            });
        });

        ui.separator();

        // Inline Create branch bar.
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut state.new_branch_name)
                    .hint_text("New branch name")
                    .desired_width(220.0),
            );
            ui.checkbox(&mut state.new_branch_checkout, "Checkout");

            let trimmed = state.new_branch_name.trim().to_string();
            let can_create = !busy && !trimmed.is_empty();
            if ui
                .add_enabled(can_create, Button::new("Create branch").rounding(Rounding::same(5.0)))
                .clicked()
            {
                let checkout = state.new_branch_checkout;
                state.new_branch_name.clear();
                action = Some(RepoControlAction::CreateBranch {
                    name: trimmed,
                    checkout,
                });
            }
        });

        // Inline rename prompt when active.
        if let Some(old_name) = state.rename_from.clone() {
            ui.add_space(4.0);
            Frame::none()
                .fill(BG_ROW_ALT)
                .stroke(Stroke::new(1.0, COLOR_ACCENT))
                .rounding(Rounding::same(6.0))
                .inner_margin(Margin::symmetric(8.0, 6.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("Rename '{old_name}' →")).small().strong(),
                            )
                            .wrap_mode(TextWrapMode::Extend),
                        );
                        ui.add(
                            TextEdit::singleline(&mut state.rename_to)
                                .hint_text("New name")
                                .desired_width(180.0),
                        );
                        let new_trimmed = state.rename_to.trim().to_string();
                        let can_rename = !busy && !new_trimmed.is_empty() && new_trimmed != old_name;
                        if ui
                            .add_enabled(
                                can_rename,
                                Button::new("Confirm").rounding(Rounding::same(5.0)),
                            )
                            .clicked()
                        {
                            state.rename_from = None;
                            state.rename_to.clear();
                            action = Some(RepoControlAction::RenameBranch {
                                old_name: old_name.clone(),
                                new_name: new_trimmed,
                            });
                        }
                        if ui
                            .add(Button::new("Cancel").rounding(Rounding::same(5.0)))
                            .clicked()
                        {
                            state.rename_from = None;
                            state.rename_to.clear();
                        }
                    });
                });
        }

        ui.add_space(6.0);

        let local_branches: Vec<&BranchInfo> = branches.iter().filter(|b| !b.is_remote).collect();
        if local_branches.is_empty() {
            ui.label(
                RichText::new("No local branches loaded.")
                    .small()
                    .color(COLOR_MUTED),
            );
            return;
        }

        for (idx, branch) in local_branches.iter().enumerate() {
            let row_bg = if idx % 2 == 0 {
                BG_ROW_ALT
            } else {
                Color32::TRANSPARENT
            };
            Frame::none()
                .fill(row_bg)
                .rounding(Rounding::same(4.0))
                .inner_margin(Margin::symmetric(8.0, 4.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if branch.is_current {
                            badge(ui, "current", COLOR_GREEN);
                        }

                        ui.add(
                            egui::Label::new(RichText::new(&branch.name).monospace().strong())
                                .wrap_mode(TextWrapMode::Extend),
                        );

                        if let Some(upstream) = &branch.upstream {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("→ {upstream}"))
                                        .small()
                                        .color(COLOR_MUTED),
                                )
                                .wrap_mode(TextWrapMode::Extend),
                            );
                        }

                        let ahead_color = if branch.ahead > 0 { COLOR_GREEN } else { COLOR_MUTED };
                        let behind_color = if branch.behind > 0 { COLOR_AMBER } else { COLOR_MUTED };
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("+{}", branch.ahead))
                                    .small()
                                    .monospace()
                                    .color(ahead_color),
                            )
                            .wrap_mode(TextWrapMode::Extend),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("-{}", branch.behind))
                                    .small()
                                    .monospace()
                                    .color(behind_color),
                            )
                            .wrap_mode(TextWrapMode::Extend),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !busy && !branch.is_current,
                                    Button::new(RichText::new("Delete").color(COLOR_RED))
                                        .rounding(Rounding::same(4.0)),
                                )
                                .clicked()
                            {
                                action = Some(RepoControlAction::DeleteBranch {
                                    name: branch.name.clone(),
                                    force: false,
                                });
                            }

                            if ui
                                .add_enabled(!busy, Button::new("Rename").rounding(Rounding::same(4.0)))
                                .clicked()
                            {
                                state.rename_from = Some(branch.name.clone());
                                state.rename_to = branch.name.clone();
                            }

                            if ui
                                .add_enabled(
                                    !busy && !branch.is_current,
                                    Button::new("Switch").rounding(Rounding::same(4.0)),
                                )
                                .clicked()
                            {
                                action = Some(RepoControlAction::SwitchBranch(branch.name.clone()));
                            }
                        });
                    });
                });
        }
    });

    action
}

fn render_stashes_section(
    ui: &mut egui::Ui,
    stashes: &[String],
    busy: bool,
) -> Option<RepoControlAction> {
    let mut action = None;

    section_card(ui, |ui| {
        ui.label(RichText::new("Stash Manager").strong().size(14.5));
        ui.separator();

        for (idx, stash) in stashes.iter().enumerate() {
            let row_bg = if idx % 2 == 0 {
                BG_ROW_ALT
            } else {
                Color32::TRANSPARENT
            };
            let stash_ref = stash_ref_from_entry(stash);

            Frame::none()
                .fill(row_bg)
                .rounding(Rounding::same(4.0))
                .inner_margin(Margin::symmetric(8.0, 4.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(stash).monospace().small())
                                .wrap_mode(TextWrapMode::Extend),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !busy,
                                    Button::new(RichText::new("Drop").color(COLOR_RED))
                                        .rounding(Rounding::same(4.0)),
                                )
                                .clicked()
                            {
                                action = Some(RepoControlAction::DropStash(stash_ref.clone()));
                            }
                            if ui
                                .add_enabled(!busy, Button::new("Pop").rounding(Rounding::same(4.0)))
                                .clicked()
                            {
                                action = Some(RepoControlAction::ApplyStash {
                                    stash_ref: stash_ref.clone(),
                                    pop: true,
                                });
                            }
                            if ui
                                .add_enabled(!busy, Button::new("Apply").rounding(Rounding::same(4.0)))
                                .clicked()
                            {
                                action = Some(RepoControlAction::ApplyStash {
                                    stash_ref: stash_ref.clone(),
                                    pop: false,
                                });
                            }
                        });
                    });
                });
        }
    });

    action
}

fn render_workflows_section(
    ui: &mut egui::Ui,
    workflows: &[WorkflowRunInfo],
    busy: bool,
) -> Option<RepoControlAction> {
    let mut action = None;

    section_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("GitHub Actions Runs").strong().size(14.5));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!busy, Button::new("Refresh").rounding(Rounding::same(5.0)))
                    .clicked()
                {
                    action = Some(RepoControlAction::ReloadWorkflows);
                }
            });
        });

        ui.separator();

        if workflows.is_empty() {
            ui.label(
                RichText::new("No workflow runs loaded.")
                    .small()
                    .color(COLOR_MUTED),
            );
            return;
        }

        for (idx, run) in workflows.iter().enumerate() {
            let row_bg = if idx % 2 == 0 {
                BG_ROW_ALT
            } else {
                Color32::TRANSPARENT
            };
            let (badge_text, badge_color) =
                workflow_badge_style(&run.status, run.conclusion.as_deref());

            Frame::none()
                .fill(row_bg)
                .rounding(Rounding::same(4.0))
                .inner_margin(Margin::symmetric(8.0, 5.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        badge(ui, badge_text, badge_color);

                        ui.add(
                            egui::Label::new(RichText::new(&run.name).strong())
                                .wrap_mode(TextWrapMode::Extend),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&run.head_branch)
                                    .small()
                                    .monospace()
                                    .color(COLOR_ACCENT),
                            )
                            .wrap_mode(TextWrapMode::Extend),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&run.updated_at).small().color(COLOR_MUTED),
                            )
                            .wrap_mode(TextWrapMode::Extend),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !run.html_url.is_empty(),
                                    Button::new("Copy URL").rounding(Rounding::same(4.0)),
                                )
                                .clicked()
                            {
                                ui.ctx().copy_text(run.html_url.clone());
                                action = Some(RepoControlAction::CopyUrl(run.html_url.clone()));
                            }

                            if ui
                                .add_enabled(!busy, Button::new("Re-run").rounding(Rounding::same(4.0)))
                                .clicked()
                            {
                                action = Some(RepoControlAction::RerunWorkflow(run.id));
                            }
                        });
                    });
                });
        }
    });

    action
}
