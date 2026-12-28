use crate::models::{LogEntry, LogLevel};
use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText, ScrollArea};

pub fn show(
    ctx: &Context,
    open: &mut bool,
    logs: &mut Vec<LogEntry>,
    palette: &FrostedPalette,
) {
    let height = if *open { 170.0 } else { 32.0 };
    egui::TopBottomPanel::bottom("console_drawer")
        .exact_height(height)
        .frame(
            egui::Frame::none()
                .fill(palette.surface_glass)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::symmetric(12.0, 6.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let arrow = if *open { "▼" } else { "▲" };
                if ui
                    .selectable_label(*open, format!("{arrow} CLI Log ({})", logs.len()))
                    .clicked()
                {
                    *open = !*open;
                }
                if let Some(last) = logs.last() {
                    if !*open {
                        ui.label(
                            RichText::new(&last.message)
                                .small()
                                .color(palette.text_muted),
                        );
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Clear").clicked() {
                        logs.clear();
                    }
                });
            });

            if *open {
                ui.add_space(4.0);
                ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for entry in logs.iter() {
                            let color = match entry.level {
                                LogLevel::Command => palette.accent,
                                LogLevel::Success => palette.success,
                                LogLevel::Warning => palette.warning,
                                LogLevel::Error => palette.danger,
                                LogLevel::Info => palette.text_muted,
                            };
                            let ts = entry.timestamp.format("%H:%M:%S");
                            ui.label(
                                RichText::new(format!("[{ts}] {}", entry.message))
                                    .monospace()
                                    .small()
                                    .color(color),
                            );
                        }
                    });
            }
        });
}
