use crate::models::{LogEntry, LogLevel};
use crate::ui::theme::{format_bytes, FrostedPalette};
use egui::{Context, RichText, ScrollArea};

#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &Context,
    open: &mut bool,
    logs: &mut Vec<LogEntry>,
    branch: &str,
    selected_count: usize,
    total_bytes: u64,
    secret_warnings: usize,
    palette: &FrostedPalette,
) {
    // Collapsible output drawer above status bar
    if *open {
        egui::TopBottomPanel::bottom("output_drawer")
            .exact_height(150.0)
            .frame(
                egui::Frame::none()
                    .fill(palette.surface_glass)
                    .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                    .inner_margin(egui::Margin::symmetric(10.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("OUTPUT").strong().small().color(palette.text_muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            *open = false;
                        }
                        if ui.small_button("Clear").clicked() {
                            logs.clear();
                        }
                    });
                });
                ui.separator();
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
            });
    }

    // VS Code-style slim bottom status bar
    egui::TopBottomPanel::bottom("status_bar")
        .exact_height(24.0)
        .frame(
            egui::Frame::none()
                .fill(palette.activity_bar)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::symmetric(10.0, 2.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(format!("⎇ {branch}")).monospace().small().color(palette.accent));
                ui.separator();
                ui.label(
                    RichText::new(format!("{selected_count} · {}", format_bytes(total_bytes)))
                        .small()
                        .color(palette.text_muted),
                );
                if secret_warnings > 0 {
                    ui.separator();
                    ui.label(RichText::new(format!("⚠ {secret_warnings}")).small().color(palette.warning));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let toggle_label = if *open { "Output ▼" } else { "Output ▲" };
                    if ui.small_button(toggle_label).clicked() {
                        *open = !*open;
                    }
                    if let Some(last) = logs.last() {
                        ui.label(
                            RichText::new(&last.message)
                                .small()
                                .color(palette.text_muted),
                        );
                    }
                });
            });
        });
}
