use crate::models::SidebarView;
use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText};

pub struct ActivityAction {
    pub open_settings: bool,
    pub toggle_palette: bool,
}

pub fn show(
    ctx: &Context,
    active_view: &mut SidebarView,
    palette: &FrostedPalette,
) -> ActivityAction {
    let mut action = ActivityAction {
        open_settings: false,
        toggle_palette: false,
    };

    egui::SidePanel::left("activity_bar")
        .exact_width(44.0)
        .resizable(false)
        .frame(
            egui::Frame::none()
                .fill(palette.activity_bar)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::symmetric(4.0, 8.0)),
        )
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                let items = [
                    (SidebarView::Explorer, "EX", "Explorer"),
                    (SidebarView::SourceControl, "SC", "Source Control"),
                    (SidebarView::Releases, "PR", "PR / Release"),
                    (SidebarView::Admin, "AD", "Repo Admin"),
                ];

                for (view, code, tip) in items {
                    let selected = *active_view == view;
                    let text_color = if selected {
                        palette.accent
                    } else {
                        palette.text_muted
                    };
                    let btn = egui::Button::new(RichText::new(code).monospace().strong().small().color(text_color))
                        .fill(if selected {
                            palette.accent_soft
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .stroke(if selected {
                            egui::Stroke::new(1.0, palette.accent)
                        } else {
                            egui::Stroke::NONE
                        })
                        .min_size(egui::vec2(34.0, 32.0));
                    if ui.add(btn).on_hover_text(tip).clicked() {
                        *active_view = view;
                    }
                    ui.add_space(4.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    let cfg_btn = egui::Button::new(RichText::new("ST").monospace().small().color(palette.text_muted))
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE)
                        .min_size(egui::vec2(34.0, 30.0));
                    if ui.add(cfg_btn).on_hover_text("Settings").clicked() {
                        action.open_settings = true;
                    }

                    let cmd_btn = egui::Button::new(RichText::new("⌘K").monospace().small().color(palette.text_muted))
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::NONE)
                        .min_size(egui::vec2(34.0, 30.0));
                    if ui.add(cmd_btn).on_hover_text("Command Palette (Ctrl+K)").clicked() {
                        action.toggle_palette = true;
                    }
                });
            });
        });

    action
}
