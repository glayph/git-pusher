//! Multi-tab IDE code editor module built with pure `eframe::egui` 0.29.

use crate::models::EditorTab;
use eframe::egui::{
    self, Button, Color32, FontId, Frame, Key, Label, Margin, Modifiers, RichText, Rounding,
    ScrollArea, Stroke, TextEdit, TextWrapMode,
};

const ACCENT: Color32 = Color32::from_rgb(56, 139, 253);
const ACCENT_GREEN: Color32 = Color32::from_rgb(46, 160, 67);
const COLOR_DIRTY: Color32 = Color32::from_rgb(210, 153, 34);
const COLOR_REMOTE: Color32 = Color32::from_rgb(88, 166, 255);
const COLOR_LOCAL: Color32 = Color32::from_rgb(63, 185, 80);
const COLOR_MUTED: Color32 = Color32::from_rgb(139, 148, 158);
const COLOR_GUTTER_TEXT: Color32 = Color32::from_rgb(110, 118, 129);
const BG_TAB_BAR: Color32 = Color32::from_rgb(22, 27, 34);
const BG_TAB_ACTIVE: Color32 = Color32::from_rgb(30, 35, 42);
const BG_TAB_INACTIVE: Color32 = Color32::from_rgb(22, 27, 34);
const BG_TOOLBAR: Color32 = Color32::from_rgb(26, 31, 39);
const BG_FIND_BAR: Color32 = Color32::from_rgb(20, 25, 31);
const BG_EDITOR: Color32 = Color32::from_rgb(13, 17, 23);
const BG_GUTTER: Color32 = Color32::from_rgb(18, 22, 29);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 54, 61);

const EDITOR_FONT_SIZE: f32 = 13.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorAction {
    SaveActive,
    SaveAndPushActive,
    CloseTab(usize),
    ReloadActive,
    CopyPath(String),
}

#[derive(Debug, Clone)]
pub struct EditorUiState {
    pub find_open: bool,
    pub find_query: String,
    pub replace_query: String,
    pub show_line_numbers: bool,
    pub wrap_lines: bool,
    pub status_hint: String,
}

impl Default for EditorUiState {
    fn default() -> Self {
        Self {
            find_open: false,
            find_query: String::new(),
            replace_query: String::new(),
            show_line_numbers: true,
            wrap_lines: false,
            status_hint: String::new(),
        }
    }
}

pub fn render_editor(
    ui: &mut egui::Ui,
    tabs: &mut [EditorTab],
    active_idx: &mut Option<usize>,
    state: &mut EditorUiState,
) -> Option<EditorAction> {
    let mut action: Option<EditorAction> = None;

    if tabs.is_empty() {
        *active_idx = None;
        Frame::none()
            .fill(BG_EDITOR)
            .inner_margin(Margin::same(24.0))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(32.0);
                    ui.label(
                        RichText::new("No open editor tabs")
                            .size(16.0)
                            .strong()
                            .color(COLOR_MUTED),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Open a local or remote file to begin editing.")
                            .small()
                            .color(COLOR_GUTTER_TEXT),
                    );
                });
            });
        return None;
    }

    // Clamp or initialize active index so it always points to a valid tab.
    let current_idx = match *active_idx {
        Some(idx) if idx < tabs.len() => idx,
        _ => {
            *active_idx = Some(0);
            0
        }
    };

    // Keyboard shortcuts: check Ctrl+Shift+S before Ctrl+S.
    let (shortcut_save_push, shortcut_save, shortcut_find) = ui.input_mut(|i| {
        let save_push = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
        let save = if save_push {
            false
        } else {
            i.consume_key(Modifiers::COMMAND, Key::S)
        };
        let find = i.consume_key(Modifiers::COMMAND, Key::F);
        (save_push, save, find)
    });

    if shortcut_save_push {
        action = Some(EditorAction::SaveAndPushActive);
    } else if shortcut_save {
        action = Some(EditorAction::SaveActive);
    }
    if shortcut_find {
        state.find_open = !state.find_open;
    }

    // 1. Top tab bar
    let mut new_active = current_idx;
    let mut tab_to_close: Option<usize> = None;

    Frame::none()
        .fill(BG_TAB_BAR)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .inner_margin(Margin::symmetric(6.0, 4.0))
        .show(ui, |ui| {
            ScrollArea::horizontal()
                .id_salt("editor_tab_bar_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (idx, tab) in tabs.iter().enumerate() {
                            let is_active = idx == current_idx;
                            let is_dirty = tab.is_dirty();
                            let fill = if is_active {
                                BG_TAB_ACTIVE
                            } else {
                                BG_TAB_INACTIVE
                            };
                            let border = if is_active {
                                Stroke::new(1.0, ACCENT)
                            } else {
                                Stroke::new(1.0, BORDER_SUBTLE)
                            };

                            Frame::none()
                                .fill(fill)
                                .stroke(border)
                                .rounding(Rounding::same(4.0))
                                .inner_margin(Margin::symmetric(8.0, 3.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;

                                        let (badge, badge_color) = if tab.is_remote {
                                            ("[R]", COLOR_REMOTE)
                                        } else {
                                            ("[L]", COLOR_LOCAL)
                                        };
                                        let title_color = if is_active {
                                            Color32::WHITE
                                        } else {
                                            COLOR_MUTED
                                        };

                                        let resp = ui
                                            .horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                ui.add(
                                                    Label::new(
                                                        RichText::new(badge)
                                                            .monospace()
                                                            .small()
                                                            .strong()
                                                            .color(badge_color),
                                                    )
                                                    .wrap_mode(TextWrapMode::Extend),
                                                );
                                                ui.add(
                                                    Label::new(
                                                        RichText::new(&tab.title)
                                                            .small()
                                                            .color(title_color),
                                                    )
                                                    .wrap_mode(TextWrapMode::Extend),
                                                );
                                                if is_dirty {
                                                    ui.add(
                                                        Label::new(
                                                            RichText::new("*")
                                                                .strong()
                                                                .color(COLOR_DIRTY),
                                                        )
                                                        .wrap_mode(TextWrapMode::Extend),
                                                    );
                                                }
                                            })
                                            .response
                                            .interact(egui::Sense::click())
                                            .on_hover_text(&tab.path);

                                        if resp.clicked() {
                                            new_active = idx;
                                        }

                                        let close_btn = ui
                                            .add(
                                                Button::new(
                                                    RichText::new("x")
                                                        .small()
                                                        .monospace()
                                                        .color(COLOR_MUTED),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Close tab");
                                        if close_btn.clicked() {
                                            tab_to_close = Some(idx);
                                        }
                                    });
                                });
                        }
                    });
                });
        });

    if new_active != current_idx {
        *active_idx = Some(new_active);
    }
    let active = active_idx.unwrap_or(0).min(tabs.len() - 1);
    let tab = &mut tabs[active];

    if let Some(close_idx) = tab_to_close {
        action = Some(EditorAction::CloseTab(close_idx));
    }

    // 2. Compact toolbar
    let line_count = tab.content.split('\n').count().max(1);
    let char_count = tab.content.chars().count();

    Frame::none()
        .fill(BG_TOOLBAR)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .inner_margin(Margin::symmetric(8.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);

                if ui
                    .add(Button::new(RichText::new("Save (Ctrl+S)").small()).rounding(Rounding::same(4.0)))
                    .clicked()
                {
                    action = Some(EditorAction::SaveActive);
                    state.status_hint = "Save requested".to_string();
                }

                if ui
                    .add(
                        Button::new(
                            RichText::new("Save & Push")
                                .small()
                                .color(Color32::WHITE),
                        )
                        .fill(ACCENT_GREEN)
                        .rounding(Rounding::same(4.0)),
                    )
                    .clicked()
                {
                    action = Some(EditorAction::SaveAndPushActive);
                    state.status_hint = "Save & push requested".to_string();
                }

                ui.separator();

                let find_btn = ui.selectable_label(state.find_open, RichText::new("Find").small());
                if find_btn.clicked() {
                    state.find_open = !state.find_open;
                }

                if ui
                    .add(Button::new(RichText::new("Reload").small()).rounding(Rounding::same(4.0)))
                    .clicked()
                {
                    action = Some(EditorAction::ReloadActive);
                    state.status_hint = "Reload requested".to_string();
                }

                ui.separator();

                ui.toggle_value(&mut state.show_line_numbers, RichText::new("Line #").small());
                ui.toggle_value(&mut state.wrap_lines, RichText::new("Wrap").small());

                ui.separator();

                if ui
                    .add(Button::new(RichText::new("Copy path").small()).rounding(Rounding::same(4.0)))
                    .clicked()
                {
                    ui.ctx().copy_text(tab.path.clone());
                    action = Some(EditorAction::CopyPath(tab.path.clone()));
                    state.status_hint = "Copied path".to_string();
                }

                if ui
                    .add(Button::new(RichText::new("Copy all").small()).rounding(Rounding::same(4.0)))
                    .clicked()
                {
                    ui.ctx().copy_text(tab.content.clone());
                    state.status_hint = "Copied all content".to_string();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        Label::new(
                            RichText::new(format!("{} lines / {} chars", line_count, char_count))
                                .small()
                                .monospace()
                                .color(COLOR_MUTED),
                        )
                        .wrap_mode(TextWrapMode::Extend),
                    );
                    if !state.status_hint.is_empty() {
                        ui.add(
                            Label::new(
                                RichText::new(&state.status_hint)
                                    .small()
                                    .color(COLOR_DIRTY),
                            )
                            .wrap_mode(TextWrapMode::Extend),
                        );
                    }
                });
            });
        });

    // 3. Collapsible Find & Replace bar
    if state.find_open {
        let match_count = if state.find_query.is_empty() {
            0
        } else {
            tab.content.matches(&state.find_query).count()
        };

        Frame::none()
            .fill(BG_FIND_BAR)
            .stroke(Stroke::new(1.0, BORDER_SUBTLE))
            .inner_margin(Margin::symmetric(8.0, 5.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);

                    ui.label(RichText::new("Find:").small().color(COLOR_MUTED));
                    ui.add(
                        TextEdit::singleline(&mut state.find_query)
                            .hint_text("Search...")
                            .desired_width(160.0),
                    );

                    ui.label(RichText::new("Replace:").small().color(COLOR_MUTED));
                    ui.add(
                        TextEdit::singleline(&mut state.replace_query)
                            .hint_text("Replace with...")
                            .desired_width(160.0),
                    );

                    let can_replace = !state.find_query.is_empty() && match_count > 0;
                    if ui
                        .add_enabled(
                            can_replace,
                            Button::new(RichText::new("Replace all").small())
                                .rounding(Rounding::same(4.0)),
                        )
                        .clicked()
                    {
                        let replaced = tab.content.matches(&state.find_query).count();
                        tab.content = tab.content.replace(&state.find_query, &state.replace_query);
                        state.status_hint = format!("Replaced {} occurrence(s)", replaced);
                    }

                    let count_label = if state.find_query.is_empty() {
                        "0 matches".to_string()
                    } else if match_count == 1 {
                        "1 match".to_string()
                    } else {
                        format!("{} matches", match_count)
                    };
                    ui.add(
                        Label::new(RichText::new(count_label).small().color(COLOR_MUTED))
                            .wrap_mode(TextWrapMode::Extend),
                    );

                    if ui
                        .add(
                            Button::new(RichText::new("x").small().monospace().color(COLOR_MUTED))
                                .frame(false),
                        )
                        .on_hover_text("Close Find & Replace (Ctrl+F)")
                        .clicked()
                    {
                        state.find_open = false;
                    }
                });
            });
    }

    // 4. Scrollable monospace code editor with synchronized optional line-number gutter
    let font_id = FontId::monospace(EDITOR_FONT_SIZE);
    let updated_line_count = tab.content.split('\n').count().max(1);
    let gutter_digits = updated_line_count.to_string().len().max(3);

    Frame::none()
        .fill(BG_EDITOR)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .inner_margin(Margin::same(0.0))
        .show(ui, |ui| {
            let scroll = if state.wrap_lines {
                ScrollArea::vertical()
            } else {
                ScrollArea::both()
            };

            scroll
                .id_salt(("editor_code_scroll", &tab.id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;

                        if state.show_line_numbers {
                            let mut gutter_text =
                                String::with_capacity(updated_line_count * (gutter_digits + 1));
                            for n in 1..=updated_line_count {
                                if n > 1 {
                                    gutter_text.push('\n');
                                }
                                use std::fmt::Write;
                                let _ = write!(gutter_text, "{:>width$}", n, width = gutter_digits);
                            }

                            Frame::none()
                                .fill(BG_GUTTER)
                                .inner_margin(Margin::symmetric(8.0, 4.0))
                                .show(ui, |ui| {
                                    ui.add(
                                        Label::new(
                                            RichText::new(gutter_text)
                                                .font(font_id.clone())
                                                .color(COLOR_GUTTER_TEXT),
                                        )
                                        .wrap_mode(TextWrapMode::Extend),
                                    );
                                });
                        }

                        let editor_width = if state.wrap_lines {
                            ui.available_width().max(120.0)
                        } else {
                            let max_cols = tab
                                .content
                                .split('\n')
                                .map(|l| l.chars().count())
                                .max()
                                .unwrap_or(0);
                            let estimated_px = (max_cols as f32 + 4.0) * (EDITOR_FONT_SIZE * 0.62);
                            estimated_px.max(ui.available_width()).max(240.0)
                        };

                        let text_edit = TextEdit::multiline(&mut tab.content)
                            .id(egui::Id::new(("editor_text_edit", &tab.id)))
                            .code_editor()
                            .lock_focus(true)
                            .font(font_id)
                            .desired_rows(28)
                            .desired_width(editor_width)
                            .frame(false)
                            .margin(Margin::symmetric(8.0, 4.0));

                        ui.add(text_edit);
                    });
                });
        });

    action
}
