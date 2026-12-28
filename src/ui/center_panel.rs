use crate::models::{CenterTab, FileEntry, RepoInfo};
use crate::ui::theme::{glass_frame, FrostedPalette};
use egui::{Context, RichText, ScrollArea};

pub struct CenterAction {
    pub create_repo: Option<(String, String, bool)>,
    pub create_pr: Option<(String, String, String, String)>,
    pub create_release: Option<(String, String, String)>,
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &Context,
    active_tab: CenterTab,
    selected_file: Option<&FileEntry>,
    preview_text: &str,
    diff_text: &str,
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
    };

    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(palette.bg_base).inner_margin(egui::Margin::same(10.0)))
        .show(ctx, |ui| {
            glass_frame(palette).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                match active_tab {
                    CenterTab::Preview => {
                        if let Some(f) = selected_file {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&f.rel_path).strong().color(palette.accent));
                                ui.label(
                                    RichText::new(format!("({} bytes)", f.size_bytes))
                                        .small()
                                        .color(palette.text_muted),
                                );
                            });
                            if let Some(warn) = &f.secret_warning {
                                ui.label(RichText::new(format!("Security warning: {warn}")).color(palette.warning));
                            }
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
                                ui.label(
                                    RichText::new("Select a file from the Explorer to preview its contents.")
                                        .color(palette.text_muted),
                                );
                            });
                        }
                    }
                    CenterTab::Diff => {
                        ui.label(RichText::new("GIT DIFF (vs HEAD)").strong().color(palette.accent));
                        ui.separator();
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
                                ui.label(RichText::new(line).monospace().color(color));
                            }
                        });
                    }
                    CenterTab::ReleasesAndPr => {
                        ui.heading(RichText::new("Pull Requests & Releases").color(palette.accent));
                        if let Some(repo) = selected_repo {
                            ui.label(RichText::new(format!("Repository: {}", repo.full_name)).small().color(palette.text_muted));
                        } else {
                            ui.label(RichText::new("Connect GitHub token and select a repository first.").color(palette.warning));
                        }
                        ui.add_space(10.0);
                        ui.separator();
                        ui.label(RichText::new("Create Pull Request").strong());
                        egui::Grid::new("pr_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            ui.label("Title:");
                            ui.text_edit_singleline(pr_title);
                            ui.end_row();
                            ui.label("Head -> Base:");
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(target_branch).monospace().color(palette.accent));
                                ui.label("->");
                                ui.add(egui::TextEdit::singleline(pr_base).desired_width(120.0));
                            });
                            ui.end_row();
                            ui.label("Body:");
                            ui.add(egui::TextEdit::multiline(pr_body).desired_rows(3).desired_width(340.0));
                            ui.end_row();
                        });
                        if ui
                            .add_enabled(
                                selected_repo.is_some() && !pr_title.trim().is_empty(),
                                egui::Button::new("Create PR on GitHub"),
                            )
                            .clicked()
                        {
                            action.create_pr = Some((
                                pr_title.trim().to_string(),
                                target_branch.to_string(),
                                pr_base.trim().to_string(),
                                pr_body.clone(),
                            ));
                        }

                        ui.add_space(14.0);
                        ui.separator();
                        ui.label(RichText::new("Publish GitHub Release").strong());
                        egui::Grid::new("rel_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            ui.label("Tag (e.g. v0.1.0):");
                            ui.text_edit_singleline(rel_tag);
                            ui.end_row();
                            ui.label("Release Name:");
                            ui.text_edit_singleline(rel_name);
                            ui.end_row();
                            ui.label("Notes:");
                            ui.add(egui::TextEdit::multiline(rel_notes).desired_rows(3).desired_width(340.0));
                            ui.end_row();
                        });
                        if ui
                            .add_enabled(
                                selected_repo.is_some() && !rel_tag.trim().is_empty(),
                                egui::Button::new("Publish Release"),
                            )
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
                        ui.heading(RichText::new("Admin Repository Control").color(palette.accent));
                        ui.add_space(8.0);
                        ui.label(RichText::new("Create New GitHub Repository").strong());
                        egui::Grid::new("new_repo_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            ui.label("Repo Name:");
                            ui.text_edit_singleline(new_repo_name);
                            ui.end_row();
                            ui.label("Description:");
                            ui.text_edit_singleline(new_repo_desc);
                            ui.end_row();
                            ui.label("Visibility:");
                            ui.checkbox(new_repo_private, "Private Repository");
                            ui.end_row();
                        });
                        if ui
                            .add_enabled(!new_repo_name.trim().is_empty(), egui::Button::new("Create Repository"))
                            .clicked()
                        {
                            action.create_repo = Some((
                                new_repo_name.trim().to_string(),
                                new_repo_desc.trim().to_string(),
                                *new_repo_private,
                            ));
                        }

                        ui.add_space(16.0);
                        ui.separator();
                        if let Some(repo) = selected_repo {
                            ui.label(RichText::new("Active Repository Details").strong());
                            ui.label(format!("Full Name: {}", repo.full_name));
                            ui.label(format!("Default Branch: {}", repo.default_branch));
                            ui.label(format!("Visibility: {}", if repo.private { "Private" } else { "Public" }));
                            ui.label(format!("Clone URL: {}", repo.clone_url));
                            if !repo.description.is_empty() {
                                ui.label(format!("Description: {}", repo.description));
                            }
                        } else {
                            ui.label(RichText::new("No repository selected.").color(palette.text_muted));
                        }
                    }
                }
            });
        });

    action
}
