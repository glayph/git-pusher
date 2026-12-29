//! Multi-tab IDE code editor module built with pure `eframe::egui` 0.29.

use crate::models::EditorTab;
use eframe::egui::{
    self, Button, Color32, FontId, Frame, Key, Label, Margin, Modifiers, RichText, Rounding,
    ScrollArea, Stroke, TextEdit, TextWrapMode,
};

const EDITOR_FONT_SIZE: f32 = 13.0;
const EDITOR_VERTICAL_MARGIN: f32 = 6.0;
const EDITOR_HORIZONTAL_MARGIN: f32 = 8.0;

struct EditorPalette {
    accent: Color32,
    accent_green: Color32,
    dirty: Color32,
    remote: Color32,
    local: Color32,
    text_active: Color32,
    text_muted: Color32,
    gutter_text: Color32,
    bg_tab_bar: Color32,
    bg_tab_active: Color32,
    bg_tab_inactive: Color32,
    bg_toolbar: Color32,
    bg_find_bar: Color32,
    bg_find_outer: Color32,
    bg_editor: Color32,
    bg_gutter: Color32,
    border_subtle: Color32,
    divider: Color32,
}

impl EditorPalette {
    fn from_dark(dark: bool) -> Self {
        if dark {
            Self {
                accent: Color32::from_rgb(56, 139, 253),
                accent_green: Color32::from_rgb(46, 160, 67),
                dirty: Color32::from_rgb(210, 153, 34),
                remote: Color32::from_rgb(88, 166, 255),
                local: Color32::from_rgb(63, 185, 80),
                text_active: Color32::from_rgb(240, 246, 252),
                text_muted: Color32::from_rgb(139, 148, 158),
                gutter_text: Color32::from_rgb(110, 118, 129),
                bg_tab_bar: Color32::from_rgb(22, 27, 34),
                bg_tab_active: Color32::from_rgb(33, 39, 48),
                bg_tab_inactive: Color32::from_rgb(22, 27, 34),
                bg_toolbar: Color32::from_rgb(26, 31, 39),
                bg_find_bar: Color32::from_rgb(24, 30, 38),
                bg_find_outer: Color32::from_rgb(17, 22, 28),
                bg_editor: Color32::from_rgb(13, 17, 23),
                bg_gutter: Color32::from_rgb(18, 22, 29),
                border_subtle: Color32::from_rgb(48, 54, 61),
                divider: Color32::from_rgb(42, 48, 56),
            }
        } else {
            Self {
                accent: Color32::from_rgb(9, 105, 218),
                accent_green: Color32::from_rgb(31, 136, 61),
                dirty: Color32::from_rgb(181, 116, 0),
                remote: Color32::from_rgb(9, 105, 218),
                local: Color32::from_rgb(26, 127, 55),
                text_active: Color32::from_rgb(31, 35, 40),
                text_muted: Color32::from_rgb(101, 109, 118),
                gutter_text: Color32::from_rgb(128, 136, 146),
                bg_tab_bar: Color32::from_rgb(240, 242, 245),
                bg_tab_active: Color32::from_rgb(255, 255, 255),
                bg_tab_inactive: Color32::from_rgb(232, 236, 241),
                bg_toolbar: Color32::from_rgb(246, 248, 250),
                bg_find_bar: Color32::from_rgb(255, 255, 255),
                bg_find_outer: Color32::from_rgb(240, 243, 246),
                bg_editor: Color32::from_rgb(255, 255, 255),
                bg_gutter: Color32::from_rgb(246, 248, 250),
                border_subtle: Color32::from_rgb(208, 215, 222),
                divider: Color32::from_rgb(216, 222, 228),
            }
        }
    }
}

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
    let dark = ui.visuals().dark_mode;
    let palette = EditorPalette::from_dark(dark);
    let mut action: Option<EditorAction> = None;

    if tabs.is_empty() {
        *active_idx = None;
        Frame::none()
            .fill(palette.bg_editor)
            .inner_margin(Margin::same(24.0))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(32.0);
                    ui.label(
                        RichText::new("No open editor tabs")
                            .size(16.0)
                            .strong()
                            .color(palette.text_muted),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Open a local or remote file to begin editing.")
                            .small()
                            .color(palette.gutter_text),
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
        .fill(palette.bg_tab_bar)
        .stroke(Stroke::new(1.0, palette.border_subtle))
        .inner_margin(Margin::symmetric(6.0, 5.0))
        .show(ui, |ui| {
            ScrollArea::horizontal()
                .id_salt("editor_tab_bar_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        for (idx, tab) in tabs.iter().enumerate() {
                            let is_active = idx == current_idx;
                            let is_dirty = tab.is_dirty();
                            let fill = if is_active {
                                palette.bg_tab_active
                            } else {
                                palette.bg_tab_inactive
                            };
                            let border = if is_active {
                                Stroke::new(1.0, palette.accent)
                            } else {
                                Stroke::new(1.0, palette.border_subtle)
                            };

                            Frame::none()
                                .fill(fill)
                                .stroke(border)
                                .rounding(Rounding::same(5.0))
                                .inner_margin(Margin::symmetric(9.0, 4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;

                                        let (badge, badge_color) = if tab.is_remote {
                                            ("[R]", palette.remote)
                                        } else {
                                            ("[L]", palette.local)
                                        };
                                        let title_color = if is_active {
                                            palette.text_active
                                        } else {
                                            palette.text_muted
                                        };

                                        let resp = ui
                                            .horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 5.0;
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
                                                            RichText::new("●")
                                                                .small()
                                                                .strong()
                                                                .color(palette.dirty),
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
                                                    RichText::new("×")
                                                        .small()
                                                        .color(palette.text_muted),
                                                )
                                                .frame(false)
                                                .min_size(egui::vec2(16.0, 16.0)),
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
        .fill(palette.bg_toolbar)
        .stroke(Stroke::new(1.0, palette.border_subtle))
        .inner_margin(Margin::symmetric(8.0, 5.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);

                if ui
                    .add(
                        Button::new(RichText::new("Save (Ctrl+S)").small())
                            .rounding(Rounding::same(4.0)),
                    )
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
                        .fill(palette.accent_green)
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
                    .add(
                        Button::new(RichText::new("Copy path").small())
                            .rounding(Rounding::same(4.0)),
                    )
                    .clicked()
                {
                    ui.ctx().copy_text(tab.path.clone());
                    action = Some(EditorAction::CopyPath(tab.path.clone()));
                    state.status_hint = "Copied path".to_string();
                }

                if ui
                    .add(
                        Button::new(RichText::new("Copy all").small())
                            .rounding(Rounding::same(4.0)),
                    )
                    .clicked()
                {
                    ui.ctx().copy_text(tab.content.clone());
                    state.status_hint = "Copied all content".to_string();
                }

                ui.separator();

                ui.add(
                    Label::new(
                        RichText::new(format!("{} lines / {} chars", line_count, char_count))
                            .small()
                            .monospace()
                            .color(palette.text_muted),
                    )
                    .wrap_mode(TextWrapMode::Extend),
                );

                if !state.status_hint.is_empty() {
                    ui.add(
                        Label::new(
                            RichText::new(&state.status_hint)
                                .small()
                                .color(palette.dirty),
                        )
                        .wrap_mode(TextWrapMode::Extend),
                    );
                }
            });
        });

    // 3. Collapsible Find & Replace bar inside subtle card frame
    if state.find_open {
        let match_count = if state.find_query.is_empty() {
            0
        } else {
            tab.content.matches(&state.find_query).count()
        };

        Frame::none()
            .fill(palette.bg_find_outer)
            .inner_margin(Margin::symmetric(8.0, 5.0))
            .show(ui, |ui| {
                Frame::none()
                    .fill(palette.bg_find_bar)
                    .stroke(Stroke::new(1.0, palette.border_subtle))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let right_reserve = 108.0_f32.min(ui.available_width() * 0.35);
                            let left_width = (ui.available_width() - right_reserve).max(120.0);

                            ui.allocate_ui_with_layout(
                                egui::vec2(left_width, 0.0),
                                egui::Layout::left_to_right(egui::Align::Center)
                                    .with_main_wrap(true),
                                |ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);

                                    ui.label(
                                        RichText::new("Find:").small().color(palette.text_muted),
                                    );
                                    ui.add(
                                        TextEdit::singleline(&mut state.find_query)
                                            .hint_text("Search...")
                                            .desired_width(150.0),
                                    );

                                    ui.label(
                                        RichText::new("Replace:")
                                            .small()
                                            .color(palette.text_muted),
                                    );
                                    ui.add(
                                        TextEdit::singleline(&mut state.replace_query)
                                            .hint_text("Replace with...")
                                            .desired_width(150.0),
                                    );

                                    let can_replace =
                                        !state.find_query.is_empty() && match_count > 0;
                                    if ui
                                        .add_enabled(
                                            can_replace,
                                            Button::new(RichText::new("Replace all").small())
                                                .rounding(Rounding::same(4.0)),
                                        )
                                        .clicked()
                                    {
                                        let replaced =
                                            tab.content.matches(&state.find_query).count();
                                        tab.content = tab
                                            .content
                                            .replace(&state.find_query, &state.replace_query);
                                        state.status_hint =
                                            format!("Replaced {} occurrence(s)", replaced);
                                    }
                                },
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;

                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("×")
                                                    .small()
                                                    .color(palette.text_muted),
                                            )
                                            .frame(false)
                                            .min_size(egui::vec2(18.0, 18.0)),
                                        )
                                        .on_hover_text("Close Find & Replace (Ctrl+F)")
                                        .clicked()
                                    {
                                        state.find_open = false;
                                    }

                                    let count_label = if state.find_query.is_empty() {
                                        "0 matches".to_string()
                                    } else if match_count == 1 {
                                        "1 match".to_string()
                                    } else {
                                        format!("{} matches", match_count)
                                    };
                                    ui.add(
                                        Label::new(
                                            RichText::new(count_label)
                                                .small()
                                                .monospace()
                                                .color(palette.text_muted),
                                        )
                                        .wrap_mode(TextWrapMode::Extend),
                                    );
                                },
                            );
                        });
                    });
            });
    }

    // 4. Scrollable monospace code editor with synchronized optional line-number gutter
    let font_id = FontId::monospace(EDITOR_FONT_SIZE);
    let updated_line_count = tab.content.split('\n').count().max(1);
    let gutter_digits = updated_line_count.to_string().len().max(3);
    let shared_margin = Margin::symmetric(EDITOR_HORIZONTAL_MARGIN, EDITOR_VERTICAL_MARGIN);

    Frame::none()
        .fill(palette.bg_editor)
        .stroke(Stroke::new(1.0, palette.border_subtle))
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
                    ui.style_mut().override_font_id = Some(font_id.clone());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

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

                            let gutter_resp = Frame::none()
                                .fill(palette.bg_gutter)
                                .inner_margin(shared_margin)
                                .show(ui, |ui| {
                                    ui.add(
                                        Label::new(
                                            RichText::new(gutter_text)
                                                .font(font_id.clone())
                                                .color(palette.gutter_text),
                                        )
                                        .selectable(false)
                                        .wrap_mode(TextWrapMode::Extend),
                                    );
                                })
                                .response;

                            let divider_x = gutter_resp.rect.right();
                            ui.painter().line_segment(
                                [
                                    egui::pos2(divider_x, gutter_resp.rect.top()),
                                    egui::pos2(divider_x, gutter_resp.rect.bottom()),
                                ],
                                Stroke::new(1.0, palette.divider),
                            );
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
                            .margin(shared_margin);

                        ui.add(text_edit);
                    });
                });
        });

    action
}
