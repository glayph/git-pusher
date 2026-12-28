use crate::models::{CenterTab, RepoInfo};
use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText};

pub struct TopBarAction {
    pub open_folder: bool,
    pub open_files: bool,
    pub open_zip: bool,
    pub refresh_repos: bool,
    pub open_palette: bool,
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
        open_palette: false,
        open_settings: false,
        repo_changed: None,
    };

    egui::TopBottomPanel::top("top_bar")
        .exact_height(38.0)
        .frame(
            egui::Frame::none()
                .fill(palette.activity_bar)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::symmetric(10.0, 4.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new("GitPush").strong().small().color(palette.accent));
                ui.separator();

                if ui.small_button("Folder").clicked() {
                    action.open_folder = true;
                }
                if ui.small_button("Files").clicked() {
                    action.open_files = true;
                }
                if ui.small_button("ZIP").clicked() {
                    action.open_zip = true;
                }
                ui.label(RichText::new(project_label).small().color(palette.text_muted));

                ui.separator();

                let current_repo_label = selected_repo
                    .and_then(|i| repos.get(i))
                    .map(|r| r.full_name.as_str())
                    .unwrap_or("Repo...");

                egui::ComboBox::from_id_salt("repo_selector")
                    .selected_text(current_repo_label)
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for (idx, repo) in repos.iter().enumerate() {
                            let tag = if repo.private { "🔒" } else { "🌐" };
                            if ui
                                .selectable_label(*selected_repo == Some(idx), format!("{tag} {}", repo.full_name))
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
                ui.selectable_value(active_tab, CenterTab::History, "History");

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(connected_user.unwrap_or("Token")).clicked() {
                        action.open_settings = true;
                    }
                    if busy {
                        ui.spinner();
                    }
                    if ui
                        .small_button(RichText::new("Ctrl+K").monospace().small().color(palette.text_muted))
                        .on_hover_text("Command Palette")
                        .clicked()
                    {
                        action.open_palette = true;
                    }
                });
            });
        });

    action
}
