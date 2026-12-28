use crate::models::{FileEntry, FileStatus};
use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText, ScrollArea};

pub struct ExplorerAction {
    pub selected_file_idx: Option<usize>,
    pub rescan: bool,
}

pub fn show(
    ctx: &Context,
    files: &mut [FileEntry],
    selected_file_idx: &mut Option<usize>,
    search: &mut String,
    palette: &FrostedPalette,
) -> ExplorerAction {
    let mut action = ExplorerAction {
        selected_file_idx: None,
        rescan: false,
    };

    egui::SidePanel::left("explorer_panel")
        .resizable(true)
        .default_width(270.0)
        .min_width(200.0)
        .frame(
            egui::Frame::none()
                .fill(palette.surface_glass)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::same(10.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("PROJECT EXPLORER").strong().small().color(palette.text_muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("↻").on_hover_text("Rescan files").clicked() {
                        action.rescan = true;
                    }
                });
            });

            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::singleline(search)
                    .hint_text("Filter files...")
                    .desired_width(f32::INFINITY),
            );

            ui.horizontal(|ui| {
                if ui.small_button("All").clicked() {
                    for f in files.iter_mut() {
                        if f.status != FileStatus::Ignored {
                            f.selected = true;
                        }
                    }
                }
                if ui.small_button("None").clicked() {
                    for f in files.iter_mut() {
                        f.selected = false;
                    }
                }
                let count = files.iter().filter(|f| f.selected).count();
                ui.label(
                    RichText::new(format!("{count}/{} selected", files.len()))
                        .small()
                        .color(palette.text_muted),
                );
            });

            ui.separator();

            if files.is_empty() {
                ui.add_space(24.0);
                ui.label(
                    RichText::new("Select a Folder, Files, or .zip archive from the top bar to begin.")
                        .color(palette.text_muted),
                );
                return;
            }

            let filter = search.trim().to_lowercase();
            ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                for (idx, file) in files.iter_mut().enumerate() {
                    if !filter.is_empty() && !file.rel_path.to_lowercase().contains(&filter) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut file.selected, "");
                        let badge_color = match file.status {
                            FileStatus::Added | FileStatus::Untracked => palette.success,
                            FileStatus::Modified => palette.accent,
                            FileStatus::Deleted => palette.danger,
                            FileStatus::Ignored => palette.text_muted,
                            FileStatus::Unchanged => palette.text_muted,
                        };
                        ui.label(
                            RichText::new(file.status.badge())
                                .monospace()
                                .strong()
                                .small()
                                .color(badge_color),
                        );

                        let is_sel = *selected_file_idx == Some(idx);
                        let name_color = if file.secret_warning.is_some() || file.large_file_warning {
                            palette.warning
                        } else if file.status == FileStatus::Ignored {
                            palette.text_muted
                        } else {
                            palette.text_primary
                        };

                        if ui
                            .selectable_label(is_sel, RichText::new(&file.rel_path).color(name_color))
                            .clicked()
                        {
                            *selected_file_idx = Some(idx);
                            action.selected_file_idx = Some(idx);
                        }

                        if file.secret_warning.is_some() {
                            ui.label(RichText::new("!").strong().color(palette.warning))
                                .on_hover_text(file.secret_warning.as_deref().unwrap_or("Secret warning"));
                        } else if file.large_file_warning {
                            ui.label(RichText::new("100M+").small().color(palette.danger))
                                .on_hover_text("Exceeds GitHub 100 MB limit (consider Git LFS)");
                        }
                    });
                }
            });
        });

    action
}
