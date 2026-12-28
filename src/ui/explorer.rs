use crate::models::{FileEntry, FileStatus};
use crate::ui::theme::{format_bytes, FrostedPalette};
use egui::{Context, RichText, ScrollArea};

pub struct ExplorerAction {
    pub selected_file_idx: Option<usize>,
    pub rescan: bool,
    pub generate_gitignore: Option<&'static str>,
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
        generate_gitignore: None,
    };

    egui::SidePanel::left("explorer_panel")
        .resizable(true)
        .default_width(250.0)
        .min_width(180.0)
        .frame(
            egui::Frame::none()
                .fill(palette.surface_glass)
                .stroke(egui::Stroke::new(1.0, palette.border_subtle))
                .inner_margin(egui::Margin::same(8.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("EXPLORER").strong().small().color(palette.text_muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("↻").on_hover_text("Rescan").clicked() {
                        action.rescan = true;
                    }
                    ui.menu_button(".gitignore", |ui| {
                        if ui.button("Rust").clicked() {
                            action.generate_gitignore = Some("rust");
                            ui.close_menu();
                        }
                        if ui.button("Node").clicked() {
                            action.generate_gitignore = Some("node");
                            ui.close_menu();
                        }
                        if ui.button("Python").clicked() {
                            action.generate_gitignore = Some("python");
                            ui.close_menu();
                        }
                        if ui.button("General").clicked() {
                            action.generate_gitignore = Some("general");
                            ui.close_menu();
                        }
                    });
                });
            });

            ui.add(
                egui::TextEdit::singleline(search)
                    .hint_text("Search files...")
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
                if ui.small_button("Invert").clicked() {
                    for f in files.iter_mut() {
                        if f.status != FileStatus::Ignored {
                            f.selected = !f.selected;
                        }
                    }
                }
            });

            ui.separator();

            if files.is_empty() {
                ui.add_space(20.0);
                ui.label(RichText::new("Drop folder or .zip here").small().color(palette.text_muted));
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
                            _ => palette.text_muted,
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

                        let resp = ui.selectable_label(
                            is_sel,
                            RichText::new(&file.rel_path).small().color(name_color),
                        );
                        if resp.clicked() {
                            *selected_file_idx = Some(idx);
                            action.selected_file_idx = Some(idx);
                        }
                        if let Some(w) = &file.secret_warning {
                            resp.on_hover_text(w);
                        } else {
                            resp.on_hover_text(format_bytes(file.size_bytes));
                        }
                    });
                }
            });
        });

    action
}
