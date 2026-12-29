use crate::models::{FileEntry, FileStatus, RemoteTreeEntry};
use eframe::egui;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplorerAction {
    OpenLocalFile(usize),
    OpenRemoteFile(String),
    CreateFile {
        parent: String,
        name: String,
        is_remote: bool,
    },
    CreateFolder {
        parent: String,
        name: String,
    },
    RenamePath {
        old_path: String,
        new_path: String,
        is_remote: bool,
    },
    DeletePath {
        path: String,
        is_remote: bool,
    },
    DuplicateLocal(String),
    AddToGitignore(String),
    CopyPath(String),
}

#[derive(Debug, Clone, Default)]
pub struct ExplorerState {
    pub show_remote_tree: bool,
    pub new_item_open: bool,
    pub new_item_is_folder: bool,
    pub new_item_path: String,
    pub rename_target: Option<String>,
    pub rename_input: String,
}

#[derive(Default)]
struct RemoteDirNode<'a> {
    dirs: BTreeMap<String, RemoteDirNode<'a>>,
    files: Vec<(String, &'a RemoteTreeEntry)>,
}

#[derive(Default)]
struct LocalDirNode<'a> {
    dirs: BTreeMap<String, LocalDirNode<'a>>,
    files: Vec<(usize, String, &'a FileEntry)>,
}

pub fn render_explorer_toolbar(
    ui: &mut egui::Ui,
    state: &mut ExplorerState,
    has_local: bool,
    has_remote: bool,
) -> Option<ExplorerAction> {
    let mut action = None;
    let dark = ui.visuals().dark_mode;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);

        let local_btn = ui
            .add_enabled(
                has_local,
                egui::SelectableLabel::new(!state.show_remote_tree, "Local"),
            )
            .on_hover_text("Browse local workspace files");
        if local_btn.clicked() {
            state.show_remote_tree = false;
        }

        let remote_btn = ui
            .add_enabled(
                has_remote,
                egui::SelectableLabel::new(state.show_remote_tree, "Remote"),
            )
            .on_hover_text("Browse remote repository files");
        if remote_btn.clicked() {
            state.show_remote_tree = true;
        }

        let can_create = if state.show_remote_tree {
            has_remote
        } else {
            has_local
        };

        if ui
            .add_enabled(can_create, egui::Button::new("+ File").small())
            .on_hover_text("Create a new file")
            .on_disabled_hover_text("Open a local or remote repository first.")
            .clicked()
        {
            state.new_item_open = true;
            state.new_item_is_folder = false;
            state.new_item_path.clear();
            state.rename_target = None;
        }

        let can_create_folder = has_local && !state.show_remote_tree;
        if ui
            .add_enabled(can_create_folder, egui::Button::new("+ Folder").small())
            .on_hover_text("Create a new local folder")
            .on_disabled_hover_text("Creating empty folders is supported in Local mode only.")
            .clicked()
        {
            state.new_item_open = true;
            state.new_item_is_folder = true;
            state.new_item_path.clear();
            state.rename_target = None;
        }
    });

    if state.new_item_open {
        ui.add_space(4.0);
        let fill = card_fill(dark);
        let stroke = card_stroke(dark);
        let header_color = title_text_color(dark);
        egui::Frame::none()
            .fill(fill)
            .stroke(stroke)
            .rounding(egui::Rounding::same(5.0))
            .inner_margin(egui::Margin::symmetric(8.0, 6.0))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 5.0);

                let kind_label = if state.new_item_is_folder {
                    "New folder"
                } else if state.show_remote_tree {
                    "New remote file"
                } else {
                    "New file"
                };

                ui.add(
                    egui::Label::new(
                        egui::RichText::new(kind_label)
                            .small()
                            .strong()
                            .color(header_color),
                    )
                    .wrap_mode(egui::TextWrapMode::Truncate),
                );

                let hint = if state.new_item_is_folder {
                    "path/to/folder"
                } else {
                    "path/to/file.rs"
                };

                let edit_resp = ui.add(
                    egui::TextEdit::singleline(&mut state.new_item_path)
                        .hint_text(hint)
                        .desired_width(f32::INFINITY),
                );

                let enter_pressed = edit_resp.lost_focus()
                    && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
                let esc_pressed = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    let trimmed = state.new_item_path.trim().to_string();
                    let valid = !trimmed.is_empty();
                    let create_clicked = ui
                        .add_enabled(valid, egui::Button::new("Create").small())
                        .clicked();

                    if (create_clicked || enter_pressed) && valid {
                        let (parent, name) = split_parent_and_name(&trimmed);
                        if !name.is_empty() {
                            action = Some(if state.new_item_is_folder {
                                ExplorerAction::CreateFolder { parent, name }
                            } else {
                                ExplorerAction::CreateFile {
                                    parent,
                                    name,
                                    is_remote: state.show_remote_tree,
                                }
                            });
                            state.new_item_open = false;
                            state.new_item_path.clear();
                        }
                    }

                    if ui.add(egui::Button::new("Cancel").small()).clicked() || esc_pressed {
                        state.new_item_open = false;
                        state.new_item_path.clear();
                    }
                });
            });
    }

    if let Some(old_path) = state.rename_target.clone() {
        ui.add_space(4.0);
        let fill = card_fill(dark);
        let stroke = card_stroke(dark);
        let header_color = title_text_color(dark);
        egui::Frame::none()
            .fill(fill)
            .stroke(stroke)
            .rounding(egui::Rounding::same(5.0))
            .inner_margin(egui::Margin::symmetric(8.0, 6.0))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 5.0);

                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("Rename: {old_path}"))
                            .small()
                            .strong()
                            .color(header_color),
                    )
                    .wrap_mode(egui::TextWrapMode::Truncate),
                )
                .on_hover_text(&old_path);

                let edit_resp = ui.add(
                    egui::TextEdit::singleline(&mut state.rename_input)
                        .hint_text("new/path/name")
                        .desired_width(f32::INFINITY),
                );

                let enter_pressed = edit_resp.lost_focus()
                    && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
                let esc_pressed = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    let new_path = normalize_rel_path(&state.rename_input);
                    let valid = !new_path.is_empty() && new_path != old_path;
                    let apply_clicked = ui
                        .add_enabled(valid, egui::Button::new("Rename").small())
                        .clicked();

                    if (apply_clicked || enter_pressed) && valid {
                        action = Some(ExplorerAction::RenamePath {
                            old_path: old_path.clone(),
                            new_path,
                            is_remote: state.show_remote_tree,
                        });
                        state.rename_target = None;
                        state.rename_input.clear();
                    }

                    if ui.add(egui::Button::new("Cancel").small()).clicked() || esc_pressed {
                        state.rename_target = None;
                        state.rename_input.clear();
                    }
                });
            });
    }

    action
}

pub fn render_remote_tree(
    ui: &mut egui::Ui,
    entries: &[RemoteTreeEntry],
    search: &str,
    state: &mut ExplorerState,
) -> Option<ExplorerAction> {
    let dark = ui.visuals().dark_mode;
    let search_lower = search.trim().to_lowercase();
    let mut root = RemoteDirNode::default();
    let mut matched_any = false;

    for entry in entries {
        if !search_lower.is_empty() && !entry.path.to_lowercase().contains(&search_lower) {
            continue;
        }
        matched_any = true;
        let normalized = normalize_rel_path(&entry.path);
        if normalized.is_empty() {
            continue;
        }

        let parts: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            continue;
        }

        if entry.is_dir {
            let mut node = &mut root;
            for part in parts {
                node = node.dirs.entry(part.to_string()).or_default();
            }
        } else {
            let (dir_parts, file_name) = (&parts[..parts.len() - 1], parts[parts.len() - 1]);
            let mut node = &mut root;
            for part in dir_parts {
                node = node.dirs.entry((*part).to_string()).or_default();
            }
            node.files.push((file_name.to_string(), entry));
        }
    }

    if !matched_any {
        let msg = if entries.is_empty() {
            "No remote files loaded."
        } else {
            "No remote files match the search filter."
        };
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(msg)
                    .small()
                    .italics()
                    .color(muted_text_color(dark)),
            )
            .wrap_mode(egui::TextWrapMode::Wrap),
        );
        return None;
    }

    ui.spacing_mut().item_spacing.y = 2.0;
    let default_open = !search_lower.is_empty();
    let mut action = None;
    render_remote_dir_node(ui, &root, "", default_open, dark, state, &mut action);
    action
}

fn render_remote_dir_node(
    ui: &mut egui::Ui,
    node: &RemoteDirNode<'_>,
    current_dir: &str,
    default_open: bool,
    dark: bool,
    state: &mut ExplorerState,
    action: &mut Option<ExplorerAction>,
) {
    let dir_color = folder_color(dark);
    for (dir_name, child) in &node.dirs {
        let full_dir = join_rel_path(current_dir, dir_name);
        let label = egui::RichText::new(format!("📁 {dir_name}"))
            .color(dir_color)
            .strong();

        ui.add_space(1.0);
        let header = egui::CollapsingHeader::new(label)
            .id_salt(("remote_dir", &full_dir))
            .default_open(default_open)
            .show(ui, |ui| {
                ui.add_space(1.0);
                render_remote_dir_node(ui, child, &full_dir, default_open, dark, state, action);
            });

        header
            .header_response
            .on_hover_text(format!("{full_dir}/\nRight-click for folder actions"))
            .context_menu(|ui| {
                if ui.button("+ File here").clicked() {
                    state.new_item_open = true;
                    state.new_item_is_folder = false;
                    state.new_item_path = format!("{full_dir}/");
                    state.rename_target = None;
                    ui.close_menu();
                }
                if ui.button("Copy path").clicked() {
                    ui.ctx().copy_text(full_dir.clone());
                    *action = Some(ExplorerAction::CopyPath(full_dir.clone()));
                    ui.close_menu();
                }
            });
    }

    for (file_name, entry) in &node.files {
        let full_path = entry.path.clone();
        let size_str = format_bytes(entry.size);

        let resp = render_file_row(
            ui,
            dark,
            FileRowContent {
                badge: None,
                icon: Some("📄"),
                file_name,
                file_muted: false,
                size_str: &size_str,
                warning: None,
            },
        );

        let tooltip = format!("{full_path}\nSize: {size_str}\nRight-click for actions");
        let resp = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tooltip);

        if resp.clicked() {
            *action = Some(ExplorerAction::OpenRemoteFile(full_path.clone()));
        }

        resp.context_menu(|ui| {
            if ui.button("Open").clicked() {
                *action = Some(ExplorerAction::OpenRemoteFile(full_path.clone()));
                ui.close_menu();
            }
            if ui.button("Rename").clicked() {
                state.rename_target = Some(full_path.clone());
                state.rename_input = full_path.clone();
                state.new_item_open = false;
                ui.close_menu();
            }
            if ui.button("Delete").clicked() {
                *action = Some(ExplorerAction::DeletePath {
                    path: full_path.clone(),
                    is_remote: true,
                });
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Copy path").clicked() {
                ui.ctx().copy_text(full_path.clone());
                *action = Some(ExplorerAction::CopyPath(full_path.clone()));
                ui.close_menu();
            }
        });
    }
}

pub fn render_local_tree(
    ui: &mut egui::Ui,
    files: &[FileEntry],
    search: &str,
    state: &mut ExplorerState,
) -> Option<ExplorerAction> {
    let dark = ui.visuals().dark_mode;
    let search_lower = search.trim().to_lowercase();
    let mut root = LocalDirNode::default();
    let mut matched_any = false;

    for (idx, entry) in files.iter().enumerate() {
        if !search_lower.is_empty() && !entry.rel_path.to_lowercase().contains(&search_lower) {
            continue;
        }
        matched_any = true;
        let normalized = normalize_rel_path(&entry.rel_path);
        if normalized.is_empty() {
            continue;
        }
        let parts: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            continue;
        }

        let (dir_parts, file_name) = (&parts[..parts.len() - 1], parts[parts.len() - 1]);
        let mut node = &mut root;
        for part in dir_parts {
            node = node.dirs.entry((*part).to_string()).or_default();
        }
        node.files.push((idx, file_name.to_string(), entry));
    }

    if !matched_any {
        let msg = if files.is_empty() {
            "No local files loaded."
        } else {
            "No local files match the search filter."
        };
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(msg)
                    .small()
                    .italics()
                    .color(muted_text_color(dark)),
            )
            .wrap_mode(egui::TextWrapMode::Wrap),
        );
        return None;
    }

    ui.spacing_mut().item_spacing.y = 2.0;
    let default_open = !search_lower.is_empty();
    let mut action = None;
    render_local_dir_node(ui, &root, "", default_open, dark, state, &mut action);
    action
}

fn render_local_dir_node(
    ui: &mut egui::Ui,
    node: &LocalDirNode<'_>,
    current_dir: &str,
    default_open: bool,
    dark: bool,
    state: &mut ExplorerState,
    action: &mut Option<ExplorerAction>,
) {
    let dir_color = folder_color(dark);
    for (dir_name, child) in &node.dirs {
        let full_dir = join_rel_path(current_dir, dir_name);
        let label = egui::RichText::new(format!("📁 {dir_name}"))
            .color(dir_color)
            .strong();

        ui.add_space(1.0);
        let header = egui::CollapsingHeader::new(label)
            .id_salt(("local_dir", &full_dir))
            .default_open(default_open)
            .show(ui, |ui| {
                ui.add_space(1.0);
                render_local_dir_node(ui, child, &full_dir, default_open, dark, state, action);
            });

        header
            .header_response
            .on_hover_text(format!("{full_dir}/\nRight-click for folder actions"))
            .context_menu(|ui| {
                if ui.button("+ File here").clicked() {
                    state.new_item_open = true;
                    state.new_item_is_folder = false;
                    state.new_item_path = format!("{full_dir}/");
                    state.rename_target = None;
                    ui.close_menu();
                }
                if ui.button("+ Folder here").clicked() {
                    state.new_item_open = true;
                    state.new_item_is_folder = true;
                    state.new_item_path = format!("{full_dir}/");
                    state.rename_target = None;
                    ui.close_menu();
                }
                if ui.button("Add to .gitignore").clicked() {
                    *action = Some(ExplorerAction::AddToGitignore(format!("{full_dir}/")));
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Copy path").clicked() {
                    ui.ctx().copy_text(full_dir.clone());
                    *action = Some(ExplorerAction::CopyPath(full_dir.clone()));
                    ui.close_menu();
                }
            });
    }

    for (idx, file_name, entry) in &node.files {
        let full_path = entry.rel_path.clone();
        let size_str = format_bytes(entry.size_bytes);
        let badge_text = entry.status.badge();
        let (badge_fg, badge_bg) = status_badge_colors(entry.status, dark);
        let file_muted = matches!(entry.status, FileStatus::Ignored);

        let warning = if let Some(msg) = entry.secret_warning.as_deref() {
            Some(("!", warning_colors(true, dark), msg))
        } else if entry.large_file_warning {
            Some(("L", warning_colors(false, dark), "Large file warning"))
        } else {
            None
        };

        let resp = render_file_row(
            ui,
            dark,
            FileRowContent {
                badge: Some((badge_text, badge_fg, badge_bg)),
                icon: None,
                file_name,
                file_muted,
                size_str: &size_str,
                warning: warning.map(|(sym, colors, _)| (sym, colors.0, colors.1)),
            },
        );

        let status_label = status_display_name(entry.status);
        let mut tooltip = format!("{full_path}\nStatus: {status_label}  •  Size: {size_str}");
        if let Some((_, _, warn_msg)) = warning {
            tooltip.push_str(&format!("\nWarning: {warn_msg}"));
        }

        let resp = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tooltip);

        if resp.clicked() {
            *action = Some(ExplorerAction::OpenLocalFile(*idx));
        }

        resp.context_menu(|ui| {
            if ui.button("Open").clicked() {
                *action = Some(ExplorerAction::OpenLocalFile(*idx));
                ui.close_menu();
            }
            if ui.button("Rename").clicked() {
                state.rename_target = Some(full_path.clone());
                state.rename_input = full_path.clone();
                state.new_item_open = false;
                ui.close_menu();
            }
            if ui.button("Duplicate").clicked() {
                *action = Some(ExplorerAction::DuplicateLocal(full_path.clone()));
                ui.close_menu();
            }
            if ui.button("Add to .gitignore").clicked() {
                *action = Some(ExplorerAction::AddToGitignore(full_path.clone()));
                ui.close_menu();
            }
            if ui.button("Delete").clicked() {
                *action = Some(ExplorerAction::DeletePath {
                    path: full_path.clone(),
                    is_remote: false,
                });
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Copy path").clicked() {
                ui.ctx().copy_text(full_path.clone());
                *action = Some(ExplorerAction::CopyPath(full_path.clone()));
                ui.close_menu();
            }
        });
    }
}

struct FileRowContent<'a> {
    badge: Option<(&'a str, egui::Color32, egui::Color32)>,
    icon: Option<&'a str>,
    file_name: &'a str,
    file_muted: bool,
    size_str: &'a str,
    warning: Option<(&'a str, egui::Color32, egui::Color32)>,
}

/// Renders a single full-width file row with right-aligned size/warnings and safe
/// filename truncation so long names never push metadata or context triggers off-screen.
fn render_file_row(ui: &mut egui::Ui, dark: bool, row: FileRowContent<'_>) -> egui::Response {
    let row_height = 22.0;
    let avail_w = ui.available_width().max(80.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(avail_w, row_height), egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);

        if resp.is_pointer_button_down_on() {
            painter.rect_filled(rect, egui::Rounding::same(4.0), row_active_fill(dark));
        } else if resp.hovered() {
            painter.rect_filled(rect, egui::Rounding::same(4.0), row_hover_fill(dark));
        }

        let pad_x = 4.0;
        let gap = 5.0;
        let center_y = rect.center().y;
        let mut left_x = rect.left() + pad_x;
        let mut right_x = rect.right() - pad_x;

        // 1. Left badge pill (local status) or file icon (remote).
        if let Some((badge_text, fg, bg)) = row.badge {
            let pill_w = 18.0;
            let pill_h = 15.0;
            let pill_rect = egui::Rect::from_center_size(
                egui::pos2(left_x + pill_w * 0.5, center_y),
                egui::vec2(pill_w, pill_h),
            );
            painter.rect_filled(pill_rect, egui::Rounding::same(3.0), bg);
            painter.text(
                pill_rect.center(),
                egui::Align2::CENTER_CENTER,
                badge_text,
                egui::FontId::monospace(10.0),
                fg,
            );
            left_x += pill_w + gap;
        } else if let Some(icon) = row.icon {
            let icon_galley = painter.layout_no_wrap(
                icon.to_string(),
                egui::FontId::proportional(12.5),
                file_text_color(dark, row.file_muted),
            );
            let icon_w = icon_galley.size().x;
            painter.galley(
                egui::pos2(left_x, center_y - icon_galley.size().y * 0.5),
                icon_galley,
                file_text_color(dark, row.file_muted),
            );
            left_x += icon_w + gap;
        }

        // 2. Right-aligned file size label.
        let size_col = size_text_color(dark);
        let size_galley = painter.layout_no_wrap(
            row.size_str.to_string(),
            egui::FontId::monospace(10.0),
            size_col,
        );
        let size_w = size_galley.size().x;
        if right_x - size_w > left_x + 24.0 {
            painter.galley(
                egui::pos2(right_x - size_w, center_y - size_galley.size().y * 0.5),
                size_galley,
                size_col,
            );
            right_x -= size_w + gap;
        }

        // 3. Optional warning badge placed just left of the file size.
        if let Some((sym, fg, bg)) = row.warning {
            let warn_w = 14.0;
            let warn_h = 14.0;
            if right_x - warn_w > left_x + 18.0 {
                let warn_rect = egui::Rect::from_center_size(
                    egui::pos2(right_x - warn_w * 0.5, center_y),
                    egui::vec2(warn_w, warn_h),
                );
                painter.rect_filled(warn_rect, egui::Rounding::same(3.0), bg);
                painter.text(
                    warn_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    sym,
                    egui::FontId::monospace(9.5),
                    fg,
                );
                right_x -= warn_w + gap;
            }
        }

        // 4. Truncated filename filling the remaining space cleanly.
        let max_name_w = (right_x - left_x).max(0.0);
        if max_name_w > 0.0 {
            let name_col = file_text_color(dark, row.file_muted);
            let mut job = egui::text::LayoutJob::single_section(
                row.file_name.to_string(),
                egui::TextFormat::simple(egui::FontId::proportional(12.5), name_col),
            );
            job.wrap = egui::text::TextWrapping {
                max_width: max_name_w,
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            let name_galley = painter.layout_job(job);
            painter.galley(
                egui::pos2(left_x, center_y - name_galley.size().y * 0.5),
                name_galley,
                name_col,
            );
        }
    }

    resp
}

fn normalize_rel_path(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_string()
}

fn split_parent_and_name(raw: &str) -> (String, String) {
    let cleaned = normalize_rel_path(raw);
    match cleaned.rsplit_once('/') {
        Some((parent, name)) => (parent.to_string(), name.to_string()),
        None => (String::new(), cleaned),
    }
}

fn join_rel_path(parent: &str, child: &str) -> String {
    if parent.is_empty() {
        child.to_string()
    } else {
        format!("{parent}/{child}")
    }
}

fn card_fill(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_rgb(24, 28, 36)
    } else {
        egui::Color32::from_rgb(241, 245, 249)
    }
}

fn card_stroke(dark: bool) -> egui::Stroke {
    if dark {
        egui::Stroke::new(1.0, egui::Color32::from_rgb(51, 65, 85))
    } else {
        egui::Stroke::new(1.0, egui::Color32::from_rgb(203, 213, 225))
    }
}

fn title_text_color(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_rgb(226, 232, 240)
    } else {
        egui::Color32::from_rgb(15, 23, 42)
    }
}

fn folder_color(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_rgb(226, 232, 240)
    } else {
        egui::Color32::from_rgb(30, 41, 59)
    }
}

fn file_text_color(dark: bool, is_muted: bool) -> egui::Color32 {
    match (dark, is_muted) {
        (true, false) => egui::Color32::from_rgb(203, 213, 225),
        (true, true) => egui::Color32::from_rgb(100, 116, 139),
        (false, false) => egui::Color32::from_rgb(30, 41, 59),
        (false, true) => egui::Color32::from_rgb(148, 163, 184),
    }
}

fn size_text_color(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_rgb(148, 163, 184)
    } else {
        egui::Color32::from_rgb(100, 116, 139)
    }
}

fn muted_text_color(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_rgb(148, 163, 184)
    } else {
        egui::Color32::from_rgb(71, 85, 105)
    }
}

fn row_hover_fill(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else {
        egui::Color32::from_rgba_unmultiplied(15, 23, 42, 14)
    }
}

fn row_active_fill(dark: bool) -> egui::Color32 {
    if dark {
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 30)
    } else {
        egui::Color32::from_rgba_unmultiplied(15, 23, 42, 24)
    }
}

fn status_badge_colors(status: FileStatus, dark: bool) -> (egui::Color32, egui::Color32) {
    match (status, dark) {
        (FileStatus::Added, true) => (
            egui::Color32::from_rgb(74, 222, 128),
            egui::Color32::from_rgba_unmultiplied(34, 197, 94, 42),
        ),
        (FileStatus::Added, false) => (
            egui::Color32::from_rgb(21, 128, 61),
            egui::Color32::from_rgba_unmultiplied(22, 163, 74, 32),
        ),
        (FileStatus::Modified, true) => (
            egui::Color32::from_rgb(251, 191, 36),
            egui::Color32::from_rgba_unmultiplied(245, 158, 11, 42),
        ),
        (FileStatus::Modified, false) => (
            egui::Color32::from_rgb(180, 83, 9),
            egui::Color32::from_rgba_unmultiplied(217, 119, 6, 32),
        ),
        (FileStatus::Deleted, true) => (
            egui::Color32::from_rgb(248, 113, 113),
            egui::Color32::from_rgba_unmultiplied(239, 68, 68, 42),
        ),
        (FileStatus::Deleted, false) => (
            egui::Color32::from_rgb(185, 28, 28),
            egui::Color32::from_rgba_unmultiplied(220, 38, 38, 30),
        ),
        (FileStatus::Untracked, true) => (
            egui::Color32::from_rgb(56, 189, 248),
            egui::Color32::from_rgba_unmultiplied(56, 189, 248, 42),
        ),
        (FileStatus::Untracked, false) => (
            egui::Color32::from_rgb(3, 105, 161),
            egui::Color32::from_rgba_unmultiplied(2, 132, 199, 28),
        ),
        (FileStatus::Ignored | FileStatus::Unchanged, true) => (
            egui::Color32::from_rgb(148, 163, 184),
            egui::Color32::from_rgba_unmultiplied(148, 163, 184, 30),
        ),
        (FileStatus::Ignored | FileStatus::Unchanged, false) => (
            egui::Color32::from_rgb(71, 85, 105),
            egui::Color32::from_rgba_unmultiplied(100, 116, 139, 26),
        ),
    }
}

fn warning_colors(is_secret: bool, dark: bool) -> (egui::Color32, egui::Color32) {
    match (is_secret, dark) {
        (true, true) => (
            egui::Color32::from_rgb(252, 165, 165),
            egui::Color32::from_rgba_unmultiplied(239, 68, 68, 56),
        ),
        (true, false) => (
            egui::Color32::from_rgb(185, 28, 28),
            egui::Color32::from_rgba_unmultiplied(220, 38, 38, 36),
        ),
        (false, true) => (
            egui::Color32::from_rgb(252, 211, 77),
            egui::Color32::from_rgba_unmultiplied(245, 158, 11, 52),
        ),
        (false, false) => (
            egui::Color32::from_rgb(180, 83, 9),
            egui::Color32::from_rgba_unmultiplied(217, 119, 6, 36),
        ),
    }
}

fn status_display_name(status: FileStatus) -> &'static str {
    match status {
        FileStatus::Added => "Added",
        FileStatus::Modified => "Modified",
        FileStatus::Deleted => "Deleted",
        FileStatus::Untracked => "Untracked",
        FileStatus::Ignored => "Ignored",
        FileStatus::Unchanged => "Unchanged",
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}
