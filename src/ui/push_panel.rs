use crate::models::{PushMode, PushProfile};
use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText};

pub struct PushPanelAction {
    pub run_dry_run: bool,
    pub run_push: bool,
    pub auto_commit_msg: bool,
    pub fetch: bool,
    pub pull_rebase: bool,
    pub stash_push: bool,
    pub stash_pop: bool,
    pub save_profile: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &Context,
    branches: &[String],
    target_branch: &mut String,
    remote_name: &mut String,
    push_mode: &mut PushMode,
    commit_message: &mut String,
    commit_description: &mut String,
    amend: &mut bool,
    optional_tag: &mut String,
    profiles: &[PushProfile],
    active_profile_idx: &mut usize,
    selected_count: usize,
    busy: bool,
    palette: &FrostedPalette,
) -> PushPanelAction {
    let mut action = PushPanelAction {
        run_dry_run: false,
        run_push: false,
        auto_commit_msg: false,
        fetch: false,
        pull_rebase: false,
        stash_push: false,
        stash_pop: false,
        save_profile: false,
    };

    egui::SidePanel::right("push_panel")
        .resizable(true)
        .default_width(250.0)
        .min_width(210.0)
        .frame(
            egui::Frame::none()
                .fill(palette.surface_glass)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::same(10.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("SOURCE CONTROL").strong().small().color(palette.text_muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Pop").on_hover_text("git stash pop").clicked() {
                        action.stash_pop = true;
                    }
                    if ui.small_button("Stash").on_hover_text("git stash push -u").clicked() {
                        action.stash_push = true;
                    }
                });
            });
            ui.separator();

            // Quick sync row
            ui.horizontal(|ui| {
                if ui.small_button("Fetch").clicked() {
                    action.fetch = true;
                }
                if ui.small_button("Pull --rebase").clicked() {
                    action.pull_rebase = true;
                }
                if !profiles.is_empty() {
                    let curr = profiles
                        .get(*active_profile_idx)
                        .map(|p| p.name.as_str())
                        .unwrap_or("main");
                    egui::ComboBox::from_id_salt("prof_sel")
                        .selected_text(curr)
                        .width(86.0)
                        .show_ui(ui, |ui| {
                            for (i, prof) in profiles.iter().enumerate() {
                                if ui.selectable_label(*active_profile_idx == i, &prof.name).clicked() {
                                    *active_profile_idx = i;
                                    *remote_name = prof.remote.clone();
                                    *target_branch = prof.target_branch.clone();
                                    *push_mode = prof.push_mode.clone();
                                }
                            }
                        });
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(remote_name).desired_width(64.0).hint_text("origin"));
                ui.label("/");
                ui.add(egui::TextEdit::singleline(target_branch).desired_width(ui.available_width()).hint_text("main"));
            });
            if branches.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    for b in branches.iter().take(5) {
                        if ui.small_button(b).clicked() {
                            *target_branch = b.clone();
                        }
                    }
                });
            }

            ui.add_space(4.0);
            egui::ComboBox::from_id_salt("push_mode_sel")
                .selected_text(push_mode.label())
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    ui.selectable_value(push_mode, PushMode::DirectPush, PushMode::DirectPush.label());
                    ui.selectable_value(push_mode, PushMode::NewBranchWithPr, PushMode::NewBranchWithPr.label());
                    ui.selectable_value(push_mode, PushMode::ForceWithLease, PushMode::ForceWithLease.label());
                    ui.selectable_value(push_mode, PushMode::ForcePush, PushMode::ForcePush.label());
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(commit_message)
                        .hint_text("Commit message")
                        .desired_width(ui.available_width() - 48.0),
                );
                if ui.small_button("Auto").on_hover_text("Suggest commit message").clicked() {
                    action.auto_commit_msg = true;
                }
            });
            ui.add(
                egui::TextEdit::multiline(commit_description)
                    .hint_text("Optional note")
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                ui.checkbox(amend, "Amend");
                ui.add(egui::TextEdit::singleline(optional_tag).hint_text("Tag").desired_width(ui.available_width()));
            });

            ui.add_space(8.0);
            let can_act = !busy && selected_count > 0 && !commit_message.trim().is_empty();

            ui.horizontal(|ui| {
                if ui
                    .add_enabled(can_act, egui::Button::new("Dry Run").min_size(egui::vec2(78.0, 30.0)))
                    .clicked()
                {
                    action.run_dry_run = true;
                }
                let push_btn = egui::Button::new(
                    RichText::new("Push").strong().color(egui::Color32::WHITE),
                )
                .fill(if *push_mode == PushMode::ForcePush {
                    palette.danger
                } else {
                    palette.accent
                })
                .min_size(egui::vec2(ui.available_width(), 30.0));
                if ui.add_enabled(can_act, push_btn).clicked() {
                    action.run_push = true;
                }
            });

            ui.add_space(6.0);
            if ui.small_button("Save Profile").clicked() {
                action.save_profile = true;
            }
        });

    action
}
