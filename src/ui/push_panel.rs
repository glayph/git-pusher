use crate::models::{PushMode, PushProfile};
use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText};

pub struct PushPanelAction {
    pub run_dry_run: bool,
    pub run_push: bool,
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
    secret_warnings: usize,
    busy: bool,
    palette: &FrostedPalette,
) -> PushPanelAction {
    let mut action = PushPanelAction {
        run_dry_run: false,
        run_push: false,
        save_profile: false,
    };

    egui::SidePanel::right("push_panel")
        .resizable(true)
        .default_width(290.0)
        .min_width(240.0)
        .frame(
            egui::Frame::none()
                .fill(palette.surface_glass)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::same(12.0)),
        )
        .show(ctx, |ui| {
            ui.label(RichText::new("PUSH & WORKFLOW CONTROL").strong().small().color(palette.text_muted));
            ui.separator();

            // Push Profile selector
            if !profiles.is_empty() {
                ui.label(RichText::new("Saved Profile").small().color(palette.text_muted));
                let curr_name = profiles
                    .get(*active_profile_idx)
                    .map(|p| p.name.as_str())
                    .unwrap_or("Default");
                egui::ComboBox::from_id_salt("profile_selector")
                    .selected_text(curr_name)
                    .width(ui.available_width())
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

            ui.add_space(6.0);
            ui.label(RichText::new("Remote Name").small().color(palette.text_muted));
            ui.text_edit_singleline(remote_name);

            ui.label(RichText::new("Target Branch").small().color(palette.text_muted));
            ui.text_edit_singleline(target_branch);
            if !branches.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for b in branches.iter().take(6) {
                        if ui.small_button(b).clicked() {
                            *target_branch = b.clone();
                        }
                    }
                });
            }

            ui.add_space(6.0);
            ui.label(RichText::new("Push Strategy").small().color(palette.text_muted));
            egui::ComboBox::from_id_salt("push_mode_selector")
                .selected_text(push_mode.label())
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    ui.selectable_value(push_mode, PushMode::DirectPush, PushMode::DirectPush.label());
                    ui.selectable_value(push_mode, PushMode::NewBranchWithPr, PushMode::NewBranchWithPr.label());
                    ui.selectable_value(push_mode, PushMode::ForceWithLease, PushMode::ForceWithLease.label());
                    ui.selectable_value(push_mode, PushMode::ForcePush, PushMode::ForcePush.label());
                });

            if *push_mode == PushMode::ForcePush {
                ui.label(
                    RichText::new("Warning: --force overwrites remote history.")
                        .small()
                        .color(palette.danger),
                );
            }

            ui.add_space(8.0);
            ui.label(RichText::new("Commit Message").small().color(palette.text_muted));
            ui.add(
                egui::TextEdit::singleline(commit_message)
                    .hint_text("feat: initial upload")
                    .desired_width(f32::INFINITY),
            );
            ui.label(RichText::new("Description (optional)").small().color(palette.text_muted));
            ui.add(
                egui::TextEdit::multiline(commit_description)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            ui.checkbox(amend, "Amend last commit (--amend)");

            ui.label(RichText::new("Optional Tag (e.g. v1.0.0)").small().color(palette.text_muted));
            ui.text_edit_singleline(optional_tag);

            ui.add_space(8.0);
            if secret_warnings > 0 {
                ui.label(
                    RichText::new(format!("⚠ {secret_warnings} file(s) flagged for secrets"))
                        .small()
                        .color(palette.warning),
                );
            }
            ui.label(
                RichText::new(format!("Ready to stage: {selected_count} file(s)"))
                    .small()
                    .color(palette.text_muted),
            );

            ui.add_space(10.0);
            let can_act = !busy && selected_count > 0 && !commit_message.trim().is_empty();

            if ui
                .add_enabled(
                    can_act,
                    egui::Button::new("Dry Run (Preview CLI)").min_size(egui::vec2(ui.available_width(), 32.0)),
                )
                .clicked()
            {
                action.run_dry_run = true;
            }

            ui.add_space(4.0);
            let push_btn = egui::Button::new(
                RichText::new("PUSH NOW").strong().color(egui::Color32::WHITE),
            )
            .fill(if *push_mode == PushMode::ForcePush {
                palette.danger
            } else {
                palette.accent
            })
            .min_size(egui::vec2(ui.available_width(), 38.0));

            if ui.add_enabled(can_act, push_btn).clicked() {
                action.run_push = true;
            }

            ui.add_space(8.0);
            if ui.small_button("Save Current Rules as Profile").clicked() {
                action.save_profile = true;
            }
        });

    action
}
