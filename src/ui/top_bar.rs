use crate::models::{CenterTab, RepoInfo};
use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText};

pub struct TopBarAction {
    pub open_folder: bool,
    pub open_files: bool,
    pub open_zip: bool,
    pub refresh_repos: bool,
    pub open_settings: bool,
    pub repo_changed: Option<usize>,
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &Context,
    project_label: &str,
    repos: &[RepoInfo],
    selected_repo: &mut Option<usize>,
    active_tab: &mut CenterTab,
    connected_user: Option<&str>,
    busy: bool,
    palette: &FrostedPalette,
) -> TopBarAction {
    let mut action = TopBarAction {
        open_folder: false,
        open_files: false,
        open_zip: false,
        refresh_repos: false,
        open_settings: false,
        repo_changed: None,
    };

    egui::TopBottomPanel::top("top_bar")
        .exact_height(50.0)
        .frame(
            egui::Frame::none()
                .fill(palette.surface_glass)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::symmetric(14.0, 8.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(
                    RichText::new("GitPush Studio")
                        .strong()
                        .size(16.0)
                        .color(palette.accent),
                );
                ui.separator();

                if ui.button("Folder").clicked() {
                    action.open_folder = true;
                }
                if ui.button("Files").clicked() {
                    action.open_files = true;
                }
                if ui.button("ZIP").clicked() {
                    action.open_zip = true;
                }

                ui.label(
                    RichText::new(project_label)
                        .small()
                        .color(palette.text_muted),
                );

                ui.separator();

                let current_repo_label = selected_repo
                    .and_then(|i| repos.get(i))
                    .map(|r| r.full_name.as_str())
                    .unwrap_or("Select Repo...");

                egui::ComboBox::from_id_salt("repo_selector")
                    .selected_text(current_repo_label)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        for (idx, repo) in repos.iter().enumerate() {
                            let tag = if repo.private { "[Private]" } else { "[Public]" };
                            let label = format!("{} {tag}", repo.full_name);
                            if ui
                                .selectable_label(*selected_repo == Some(idx), label)
                                .clicked()
                            {
                                *selected_repo = Some(idx);
                                action.repo_changed = Some(idx);
                            }
                        }
                    });

                if ui.small_button("↻").on_hover_text("Refresh repos").clicked() {
                    action.refresh_repos = true;
                }

                ui.separator();
                ui.selectable_value(active_tab, CenterTab::Preview, "Preview");
                ui.selectable_value(active_tab, CenterTab::Diff, "Diff");
                ui.selectable_value(active_tab, CenterTab::ReleasesAndPr, "PR / Release");
                ui.selectable_value(active_tab, CenterTab::RepoAdmin, "Admin");

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Settings").clicked() {
                        action.open_settings = true;
                    }
                    if busy {
                        ui.spinner();
                    }
                    if let Some(user) = connected_user {
                        ui.label(
                            RichText::new(format!("@{user}"))
                                .small()
                                .color(palette.success),
                        );
                    } else {
                        ui.label(
                            RichText::new("No Token")
                                .small()
                                .color(palette.warning),
                        );
                    }
                });
            });
        });

    action
}
