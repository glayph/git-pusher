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

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);

        let local_btn = ui.add_enabled(
            has_local,
            egui::SelectableLabel::new(!state.show_remote_tree, "Local"),
        );
        if local_btn.clicked() {
            state.show_remote_tree = false;
        }

        let remote_btn = ui.add_enabled(
            has_remote,
            egui::SelectableLabel::new(state.show_remote_tree, "Remote"),
        );
        if remote_btn.clicked() {
            state.show_remote_tree = true;
        }

        ui.separator();

        let can_create = if state.show_remote_tree {
            has_remote
        } else {
            has_local
        };

        if ui
            .add_enabled(can_create, egui::Button::new("+ File").small())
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
        let fill = ui.visuals().extreme_bg_color;
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        egui::Frame::none()
            .fill(fill)
            .stroke(stroke)
            .rounding(egui::Rounding::same(4.0))
            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
            .show(ui, |ui| {
                let kind_label = if state.new_item_is_folder {
                    "New folder"
                } else if state.show_remote_tree {
                    "New remote file"
                } else {
                    "New file"
                };

                ui.add(
                    egui::Label::new(egui::RichText::new(kind_label).small().strong())
                        .wrap_mode(egui::TextWrapMode::Extend),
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

                ui.horizontal(|ui| {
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
        let fill = ui.visuals().extreme_bg_color;
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        egui::Frame::none()
            .fill(fill)
            .stroke(stroke)
            .rounding(egui::Rounding::same(4.0))
            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("Rename: {old_path}"))
                            .small()
                            .strong(),
                    )
                    .wrap_mode(egui::TextWrapMode::Extend),
                );

                let edit_resp = ui.add(
                    egui::TextEdit::singleline(&mut state.rename_input)
                        .hint_text("new/path/name")
                        .desired_width(f32::INFINITY),
                );

                let enter_pressed = edit_resp.lost_focus()
                    && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
                let esc_pressed = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));

                ui.horizontal(|ui| {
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
        ui.add(
            egui::Label::new(egui::RichText::new(msg).weak().italics())
                .wrap_mode(egui::TextWrapMode::Extend),
        );
        return None;
    }

    let default_open = !search_lower.is_empty();
    let mut action = None;
    render_remote_dir_node(ui, &root, "", default_open, state, &mut action);
    action
}

fn render_remote_dir_node(
    ui: &mut egui::Ui,
    node: &RemoteDirNode<'_>,
    current_dir: &str,
    default_open: bool,
    state: &mut ExplorerState,
    action: &mut Option<ExplorerAction>,
) {
    for (dir_name, child) in &node.dirs {
        let full_dir = join_rel_path(current_dir, dir_name);
        let header = egui::CollapsingHeader::new(format!("📁 {dir_name}"))
            .id_salt(("remote_dir", &full_dir))
            .default_open(default_open)
            .show(ui, |ui| {
                render_remote_dir_node(ui, child, &full_dir, default_open, state, action);
            });

        header.header_response.context_menu(|ui| {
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

        let resp = egui::Frame::none()
            .inner_margin(egui::Margin::symmetric(4.0, 2.0))
            .rounding(egui::Rounding::same(3.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let btn = ui.add(
                        egui::Button::new(format!("📄 {file_name}"))
                            .frame(false),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&size_str).small().weak().monospace(),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
                    btn
                })
                .inner
            })
            .inner;

        let resp = resp.on_hover_text(&full_path);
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
        ui.add(
            egui::Label::new(egui::RichText::new(msg).weak().italics())
                .wrap_mode(egui::TextWrapMode::Extend),
        );
        return None;
    }

    let default_open = !search_lower.is_empty();
    let mut action = None;
    render_local_dir_node(ui, &root, "", default_open, state, &mut action);
    action
}

fn render_local_dir_node(
    ui: &mut egui::Ui,
    node: &LocalDirNode<'_>,
    current_dir: &str,
    default_open: bool,
    state: &mut ExplorerState,
    action: &mut Option<ExplorerAction>,
) {
    for (dir_name, child) in &node.dirs {
        let full_dir = join_rel_path(current_dir, dir_name);
        let header = egui::CollapsingHeader::new(format!("📁 {dir_name}"))
            .id_salt(("local_dir", &full_dir))
            .default_open(default_open)
            .show(ui, |ui| {
                render_local_dir_node(ui, child, &full_dir, default_open, state, action);
            });

        header.header_response.context_menu(|ui| {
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
        let badge = entry.status.badge();
        let badge_color = status_color(entry.status);

        let resp = egui::Frame::none()
            .inner_margin(egui::Margin::symmetric(4.0, 2.0))
            .rounding(egui::Rounding::same(3.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(badge)
                                .small()
                                .strong()
                                .monospace()
                                .color(badge_color),
                        )
                        .wrap_mode(egui::TextWrapMode::Extend),
                    );
                    let btn = ui.add(egui::Button::new(file_name).frame(false));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&size_str).small().weak().monospace(),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                        if entry.secret_warning.is_some() {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new("!")
                                        .small()
                                        .strong()
                                        .color(egui::Color32::from_rgb(239, 68, 68)),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            )
                            .on_hover_text(entry.secret_warning.as_deref().unwrap_or("Secret warning"));
                        } else if entry.large_file_warning {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new("L")
                                        .small()
                                        .strong()
                                        .color(egui::Color32::from_rgb(245, 158, 11)),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            )
                            .on_hover_text("Large file warning");
                        }
                    });
                    btn
                })
                .inner
            })
            .inner;

        let resp = resp.on_hover_text(&full_path);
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

fn status_color(status: FileStatus) -> egui::Color32 {
    match status {
        FileStatus::Added => egui::Color32::from_rgb(34, 197, 94),
        FileStatus::Modified => egui::Color32::from_rgb(245, 158, 11),
        FileStatus::Deleted => egui::Color32::from_rgb(239, 68, 68),
        FileStatus::Untracked => egui::Color32::from_rgb(56, 189, 248),
        FileStatus::Ignored => egui::Color32::from_rgb(148, 163, 184),
        FileStatus::Unchanged => egui::Color32::from_rgb(148, 163, 184),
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
