use crate::models::{CenterTab, FileEntry, RepoInfo};
use crate::ui::theme::{format_bytes, FrostedPalette};
use egui::{Context, RichText, ScrollArea};

pub struct CenterAction {
    pub create_repo: Option<(String, String, bool)>,
    pub create_pr: Option<(String, String, String, String)>,
    pub create_release: Option<(String, String, String)>,
    pub refresh_history: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &Context,
    active_tab: CenterTab,
    selected_file: Option<&FileEntry>,
    preview_text: &str,
    diff_text: &str,
    history_text: &str,
    selected_repo: Option<&RepoInfo>,
    target_branch: &str,
    new_repo_name: &mut String,
    new_repo_desc: &mut String,
    new_repo_private: &mut bool,
    pr_title: &mut String,
    pr_base: &mut String,
    pr_body: &mut String,
    rel_tag: &mut String,
    rel_name: &mut String,
    rel_notes: &mut String,
    palette: &FrostedPalette,
) -> CenterAction {
    let mut action = CenterAction {
        create_repo: None,
        create_pr: None,
        create_release: None,
        refresh_history: false,
    };

    egui::CentralPanel::default()
        .frame(
            egui::Frame::none()
                .fill(palette.bg_base)
                .inner_margin(egui::Margin::same(10.0)),
        )
        .show(ctx, |ui| {
            match active_tab {
                CenterTab::Preview => {
                    if let Some(f) = selected_file {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&f.rel_path).monospace().strong().color(palette.text_primary));
                            ui.label(
                                RichText::new(format_bytes(f.size_bytes))
                                    .small()
                                    .color(palette.text_muted),
                            );
                            if let Some(warn) = &f.secret_warning {
                                ui.label(RichText::new(format!("⚠ {warn}")).small().color(palette.warning));
                            }
                        });
                        ui.separator();
                        ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut preview_text.to_string())
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .interactive(false),
                            );
                        });
                    } else {
                        ui.centered_and_justified(|ui| {
                            ui.label(RichText::new("Ctrl+K  Commands").monospace().color(palette.text_muted));
                        });
                    }
                }
                CenterTab::Diff => {
                    if diff_text.trim().is_empty() {
                        ui.centered_and_justified(|ui| {
                            ui.label(RichText::new("No diff").color(palette.text_muted));
                        });
                    } else {
                        ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
                            for line in diff_text.lines() {
                                let color = if line.starts_with('+') && !line.starts_with("+++") {
                                    palette.success
                                } else if line.starts_with('-') && !line.starts_with("---") {
                                    palette.danger
                                } else if line.starts_with("@@") {
                                    palette.accent
                                } else {
                                    palette.text_primary
                                };
                                ui.label(RichText::new(line).monospace().small().color(color));
                            }
                        });
                    }
                }
                CenterTab::History => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("COMMIT HISTORY").strong().small().color(palette.text_muted));
                        if ui.small_button("↻").clicked() {
                            action.refresh_history = true;
                        }
                    });
                    ui.separator();
                    ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
                        ui.label(RichText::new(history_text).monospace().small().color(palette.text_primary));
                    });
                }
                CenterTab::ReleasesAndPr => {
                    ui.label(RichText::new("PULL REQUEST").strong().small().color(palette.text_muted));
                    ui.separator();
                    egui::Grid::new("pr_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("Title");
                        ui.text_edit_singleline(pr_title);
                        ui.end_row();
                        ui.label("Branch");
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(target_branch).monospace().color(palette.accent));
                            ui.label("→");
                            ui.add(egui::TextEdit::singleline(pr_base).desired_width(120.0));
                        });
                        ui.end_row();
                        ui.label("Body");
                        ui.add(egui::TextEdit::multiline(pr_body).desired_rows(2).desired_width(320.0));
                        ui.end_row();
                    });
                    if ui
                        .add_enabled(selected_repo.is_some() && !pr_title.trim().is_empty(), egui::Button::new("Create PR"))
                        .clicked()
                    {
                        action.create_pr = Some((
                            pr_title.trim().to_string(),
                            target_branch.to_string(),
                            pr_base.trim().to_string(),
                            pr_body.clone(),
                        ));
                    }

                    ui.add_space(16.0);
                    ui.label(RichText::new("RELEASE").strong().small().color(palette.text_muted));
                    ui.separator();
                    egui::Grid::new("rel_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("Tag");
                        ui.add(egui::TextEdit::singleline(rel_tag).hint_text("v0.1.0"));
                        ui.end_row();
                        ui.label("Name");
                        ui.text_edit_singleline(rel_name);
                        ui.end_row();
                        ui.label("Notes");
                        ui.add(egui::TextEdit::multiline(rel_notes).desired_rows(2).desired_width(320.0));
                        ui.end_row();
                    });
                    if ui
                        .add_enabled(selected_repo.is_some() && !rel_tag.trim().is_empty(), egui::Button::new("Publish Release"))
                        .clicked()
                    {
                        action.create_release = Some((
                            rel_tag.trim().to_string(),
                            rel_name.trim().to_string(),
                            rel_notes.clone(),
                        ));
                    }
                }
                CenterTab::RepoAdmin => {
                    ui.label(RichText::new("NEW REPOSITORY").strong().small().color(palette.text_muted));
                    ui.separator();
                    egui::Grid::new("new_repo_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(new_repo_name);
                        ui.end_row();
                        ui.label("Desc");
                        ui.text_edit_singleline(new_repo_desc);
                        ui.end_row();
                        ui.label("Private");
                        ui.checkbox(new_repo_private, "");
                        ui.end_row();
                    });
                    if ui
                        .add_enabled(!new_repo_name.trim().is_empty(), egui::Button::new("Create"))
                        .clicked()
                    {
                        action.create_repo = Some((
                            new_repo_name.trim().to_string(),
                            new_repo_desc.trim().to_string(),
                            *new_repo_private,
                        ));
                    }

                    if let Some(repo) = selected_repo {
                        ui.add_space(16.0);
                        ui.label(RichText::new("ACTIVE REPO").strong().small().color(palette.text_muted));
                        ui.separator();
                        ui.label(RichText::new(&repo.full_name).monospace().strong());
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                repo.default_branch,
                                if repo.private { "private" } else { "public" }
                            ))
                            .small()
                            .color(palette.text_muted),
                        );
                        ui.label(RichText::new(&repo.clone_url).monospace().small().color(palette.accent));
                    }
                }
            }
        });

    action
}
