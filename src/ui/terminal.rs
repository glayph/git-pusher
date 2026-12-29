//! Interactive Git Terminal bar and Ctrl+K Command Palette modal (`eframe::egui` 0.29).
use crate::models::CenterTab;
use eframe::egui::{
    self, Align2, Button, Color32, Frame, Key, Margin, RichText, Rounding, ScrollArea, Stroke,
    TextEdit, TextWrapMode,
};

#[derive(Clone, Copy)]
struct TerminalTheme {
    accent: Color32,
    accent_green: Color32,
    text_primary: Color32,
    muted: Color32,
    bg_input: Color32,
    bg_panel: Color32,
    bg_chip: Color32,
    bg_row_highlight: Color32,
    bg_row_hover: Color32,
    border_subtle: Color32,
}

impl TerminalTheme {
    fn from_dark(dark: bool) -> Self {
        if dark {
            Self {
                accent: Color32::from_rgb(56, 139, 253),
                accent_green: Color32::from_rgb(63, 185, 80),
                text_primary: Color32::from_rgb(230, 237, 243),
                muted: Color32::from_rgb(139, 148, 158),
                bg_input: Color32::from_rgb(13, 17, 23),
                bg_panel: Color32::from_rgb(26, 31, 39),
                bg_chip: Color32::from_rgb(38, 45, 55),
                bg_row_highlight: Color32::from_rgba_unmultiplied(56, 139, 253, 46),
                bg_row_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 14),
                border_subtle: Color32::from_rgb(48, 54, 61),
            }
        } else {
            Self {
                accent: Color32::from_rgb(9, 105, 218),
                accent_green: Color32::from_rgb(26, 127, 55),
                text_primary: Color32::from_rgb(31, 35, 40),
                muted: Color32::from_rgb(87, 96, 106),
                bg_input: Color32::from_rgb(246, 248, 250),
                bg_panel: Color32::from_rgb(255, 255, 255),
                bg_chip: Color32::from_rgb(234, 238, 242),
                bg_row_highlight: Color32::from_rgba_unmultiplied(9, 105, 218, 24),
                bg_row_hover: Color32::from_rgba_unmultiplied(31, 35, 40, 12),
                border_subtle: Color32::from_rgb(208, 215, 222),
            }
        }
    }
}

const QUICK_COMMANDS: &[&str] = &[
    "status",
    "branch -a",
    "log -n 5 --oneline",
    "diff --stat",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteAction {
    OpenFolder,
    OpenPatch,
    Rescan,
    ToggleLog,
    ToggleTheme,
    SwitchTab(CenterTab),
    RunSync(&'static str),
    OpenSettings,
    PushDryRun,
    PushNow,
}

#[derive(Debug, Clone, Default)]
pub struct TerminalState {
    pub command_input: String,
    pub history_cursor: Option<usize>,
    pub palette_open: bool,
    pub palette_query: String,
}

struct PaletteCommand {
    label: &'static str,
    category: &'static str,
    shortcut: &'static str,
    action: PaletteAction,
}

const PALETTE_COMMANDS: &[PaletteCommand] = &[
    PaletteCommand {
        label: "Open Folder",
        category: "File",
        shortcut: "Ctrl+O",
        action: PaletteAction::OpenFolder,
    },
    PaletteCommand {
        label: "Open Patch",
        category: "File",
        shortcut: "",
        action: PaletteAction::OpenPatch,
    },
    PaletteCommand {
        label: "Open Editor",
        category: "View",
        shortcut: "",
        action: PaletteAction::SwitchTab(CenterTab::Editor),
    },
    PaletteCommand {
        label: "Open Repo Control",
        category: "View",
        shortcut: "",
        action: PaletteAction::SwitchTab(CenterTab::RepoControl),
    },
    PaletteCommand {
        label: "Open Diff",
        category: "View",
        shortcut: "",
        action: PaletteAction::SwitchTab(CenterTab::Diff),
    },
    PaletteCommand {
        label: "Open History",
        category: "View",
        shortcut: "",
        action: PaletteAction::SwitchTab(CenterTab::History),
    },
    PaletteCommand {
        label: "Open PR & Release",
        category: "View",
        shortcut: "",
        action: PaletteAction::SwitchTab(CenterTab::Release),
    },
    PaletteCommand {
        label: "Push Now",
        category: "Git",
        shortcut: "Ctrl+Enter",
        action: PaletteAction::PushNow,
    },
    PaletteCommand {
        label: "Dry Run",
        category: "Git",
        shortcut: "",
        action: PaletteAction::PushDryRun,
    },
    PaletteCommand {
        label: "Fetch",
        category: "Sync",
        shortcut: "",
        action: PaletteAction::RunSync("fetch"),
    },
    PaletteCommand {
        label: "Pull Rebase",
        category: "Sync",
        shortcut: "",
        action: PaletteAction::RunSync("pull"),
    },
    PaletteCommand {
        label: "Stash",
        category: "Sync",
        shortcut: "",
        action: PaletteAction::RunSync("stash"),
    },
    PaletteCommand {
        label: "Pop Stash",
        category: "Sync",
        shortcut: "",
        action: PaletteAction::RunSync("pop"),
    },
    PaletteCommand {
        label: "Toggle Theme",
        category: "View",
        shortcut: "",
        action: PaletteAction::ToggleTheme,
    },
    PaletteCommand {
        label: "Toggle Log",
        category: "View",
        shortcut: "Ctrl+`",
        action: PaletteAction::ToggleLog,
    },
    PaletteCommand {
        label: "Rescan",
        category: "Repo",
        shortcut: "Ctrl+R",
        action: PaletteAction::Rescan,
    },
    PaletteCommand {
        label: "Settings",
        category: "App",
        shortcut: "Ctrl+,",
        action: PaletteAction::OpenSettings,
    },
];

/// Case-insensitive substring or subsequence fuzzy match.
/// Returns `Some(score)` where lower is better, or `None` if not matched.
fn fuzzy_score(query: &str, candidate: &str) -> Option<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let c = candidate.to_lowercase();
    if let Some(pos) = c.find(&q) {
        return Some(pos);
    }
    // Subsequence match fallback
    let mut c_chars = c.char_indices();
    let mut score = 100usize;
    let mut last_pos = 0usize;
    for qch in q.chars() {
        let mut found = false;
        for (idx, cch) in c_chars.by_ref() {
            if cch == qch {
                score = score.saturating_add(idx.saturating_sub(last_pos));
                last_pos = idx + cch.len_utf8();
                found = true;
                break;
            }
        }
        if !found {
            return None;
        }
    }
    Some(score)
}

/// Renders an interactive `$ git` command input bar with quick-command chips
/// and Up/Down arrow history navigation. Returns `Some(command)` when submitted.
pub fn render_terminal_bar(
    ui: &mut egui::Ui,
    state: &mut TerminalState,
    history: &[String],
    busy: bool,
    has_local: bool,
) -> Option<String> {
    let dark = ui.visuals().dark_mode;
    let theme = TerminalTheme::from_dark(dark);
    let mut submitted: Option<String> = None;
    let enabled = !busy && has_local;

    Frame::none()
        .fill(theme.bg_panel)
        .stroke(Stroke::new(1.0, theme.border_subtle))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::same(8.0))
        .show(ui, |ui| {
            // Quick-command chips row
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
                ui.add(
                    egui::Label::new(RichText::new("Quick:").small().color(theme.muted))
                        .wrap_mode(TextWrapMode::Extend),
                );
                for &cmd in QUICK_COMMANDS {
                    let chip = Button::new(
                        RichText::new(cmd)
                            .monospace()
                            .small()
                            .color(theme.text_primary),
                    )
                    .fill(theme.bg_chip)
                    .stroke(Stroke::new(1.0, theme.border_subtle))
                    .rounding(Rounding::same(10.0));
                    if ui.add_enabled(enabled, chip).clicked() {
                        submitted = Some(cmd.to_string());
                    }
                }
            });

            ui.add_space(6.0);

            // `$ git <input> [Copy] [Run]` row — wraps cleanly inside narrow drawers
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new("$ git")
                            .monospace()
                            .strong()
                            .color(theme.accent_green),
                    )
                    .wrap_mode(TextWrapMode::Extend),
                );

                let input_id = ui.id().with("git_terminal_input");
                let hint = if !has_local {
                    "Open a local repository first..."
                } else if busy {
                    "Command running..."
                } else {
                    "status, log -n 5 --oneline, diff --stat ..."
                };

                let reserve_right = 128.0;
                let input_width = (ui.available_width() - reserve_right).clamp(120.0, 640.0);

                let response = ui.add_enabled(
                    enabled,
                    TextEdit::singleline(&mut state.command_input)
                        .id(input_id)
                        .font(egui::TextStyle::Monospace)
                        .hint_text(hint)
                        .desired_width(input_width),
                );

                // History navigation & Enter submission when focused
                if response.has_focus() && enabled {
                    let (up, down, enter) = ui.input(|i| {
                        (
                            i.key_pressed(Key::ArrowUp),
                            i.key_pressed(Key::ArrowDown),
                            i.key_pressed(Key::Enter),
                        )
                    });

                    if up && !history.is_empty() {
                        let next_idx = match state.history_cursor {
                            None => history.len() - 1,
                            Some(idx) => idx.saturating_sub(1),
                        };
                        state.history_cursor = Some(next_idx);
                        state.command_input = history[next_idx].clone();
                    } else if down && !history.is_empty() {
                        match state.history_cursor {
                            Some(idx) if idx + 1 < history.len() => {
                                let next_idx = idx + 1;
                                state.history_cursor = Some(next_idx);
                                state.command_input = history[next_idx].clone();
                            }
                            Some(_) => {
                                state.history_cursor = None;
                                state.command_input.clear();
                            }
                            None => {}
                        }
                    } else if enter {
                        let trimmed = state.command_input.trim().to_string();
                        if !trimmed.is_empty() {
                            submitted = Some(trimmed);
                            state.command_input.clear();
                            state.history_cursor = None;
                        }
                    }
                }

                let has_text = !state.command_input.trim().is_empty();

                let copy_btn = Button::new(RichText::new("Copy").small())
                    .rounding(Rounding::same(5.0))
                    .min_size(egui::vec2(50.0, 24.0));
                if ui
                    .add_enabled(has_text, copy_btn)
                    .on_hover_text("Copy full git command")
                    .clicked()
                {
                    let full = format!("git {}", state.command_input.trim());
                    ui.ctx().copy_text(full);
                }

                let run_active = enabled && has_text;
                let run_text_color = if run_active {
                    Color32::WHITE
                } else {
                    theme.muted
                };
                let run_btn = Button::new(RichText::new("Run").strong().color(run_text_color))
                    .fill(if run_active {
                        theme.accent
                    } else {
                        theme.bg_chip
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if run_active {
                            theme.accent
                        } else {
                            theme.border_subtle
                        },
                    ))
                    .rounding(Rounding::same(5.0))
                    .min_size(egui::vec2(52.0, 24.0));
                if ui.add_enabled(run_active, run_btn).clicked() {
                    let trimmed = state.command_input.trim().to_string();
                    submitted = Some(trimmed);
                    state.command_input.clear();
                    state.history_cursor = None;
                }
            });
        });

    submitted
}

/// Renders a centered Command Palette modal (`Ctrl+K`) with instant fuzzy/substring
/// filtering over all IDE commands. Pressing `Esc` closes the modal.
pub fn render_command_palette(
    ctx: &egui::Context,
    state: &mut TerminalState,
) -> Option<PaletteAction> {
    if !state.palette_open {
        return None;
    }

    // Esc closes the palette immediately
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.palette_open = false;
        state.palette_query.clear();
        return None;
    }

    let dark = ctx.style().visuals.dark_mode;
    let theme = TerminalTheme::from_dark(dark);
    let modal_width = (ctx.screen_rect().width() - 32.0).clamp(280.0, 540.0);

    let mut chosen: Option<PaletteAction> = None;
    let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter));

    egui::Window::new("Command Palette")
        .id(egui::Id::new("command_palette_modal"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, egui::vec2(0.0, 88.0))
        .fixed_size(egui::vec2(modal_width, 0.0))
        .frame(
            Frame::none()
                .fill(theme.bg_panel)
                .stroke(Stroke::new(1.0, theme.border_subtle))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::same(14.0)),
        )
        .show(ctx, |ui| {
            let dark = ui.visuals().dark_mode;
            let theme = TerminalTheme::from_dark(dark);

            // Search input header
            Frame::none()
                .fill(theme.bg_input)
                .stroke(Stroke::new(1.0, theme.accent))
                .rounding(Rounding::same(7.0))
                .inner_margin(Margin::symmetric(10.0, 8.0))
                .show(ui, |ui| {
                    let search_resp = ui.add(
                        TextEdit::singleline(&mut state.palette_query)
                            .id(egui::Id::new("command_palette_query"))
                            .hint_text("Type a command... (Esc to close)")
                            .frame(false)
                            .desired_width(f32::INFINITY),
                    );
                    if !search_resp.has_focus() {
                        search_resp.request_focus();
                    }
                });

            ui.add_space(10.0);

            // Filter and rank commands
            let mut matches: Vec<(usize, &PaletteCommand)> = PALETTE_COMMANDS
                .iter()
                .filter_map(|cmd| {
                    let score = fuzzy_score(&state.palette_query, cmd.label)
                        .or_else(|| fuzzy_score(&state.palette_query, cmd.category).map(|s| s + 50));
                    score.map(|s| (s, cmd))
                })
                .collect();
            matches.sort_by_key(|(score, cmd)| (*score, cmd.label));

            if matches.is_empty() {
                ui.add_space(10.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No matching commands.")
                            .italics()
                            .color(theme.muted),
                    );
                });
                ui.add_space(10.0);
                return;
            }

            if enter_pressed {
                chosen = Some(matches[0].1.action);
            }

            ScrollArea::vertical()
                .max_height(320.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
                    for (idx, (_, cmd)) in matches.iter().enumerate() {
                        let is_top = idx == 0;
                        let row_id = ui.id().with(("palette_row", idx));
                        let was_hovered = ui
                            .ctx()
                            .data(|d| d.get_temp::<bool>(row_id).unwrap_or(false));
                        let row_fill = if is_top {
                            theme.bg_row_highlight
                        } else if was_hovered {
                            theme.bg_row_hover
                        } else {
                            Color32::TRANSPARENT
                        };
                        let row_stroke = if is_top {
                            Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(
                                    theme.accent.r(),
                                    theme.accent.g(),
                                    theme.accent.b(),
                                    90,
                                ),
                            )
                        } else {
                            Stroke::NONE
                        };

                        let resp = Frame::none()
                            .fill(row_fill)
                            .stroke(row_stroke)
                            .rounding(Rounding::same(6.0))
                            .inner_margin(Margin::symmetric(10.0, 7.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(cmd.label)
                                                .strong()
                                                .color(theme.text_primary),
                                        )
                                        .wrap_mode(TextWrapMode::Extend),
                                    );
                                    Frame::none()
                                        .fill(theme.bg_chip)
                                        .rounding(Rounding::same(4.0))
                                        .inner_margin(Margin::symmetric(6.0, 1.5))
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(cmd.category)
                                                        .small()
                                                        .color(theme.muted),
                                                )
                                                .wrap_mode(TextWrapMode::Extend),
                                            );
                                        });
                                    if !cmd.shortcut.is_empty() {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                Frame::none()
                                                    .fill(theme.bg_input)
                                                    .stroke(Stroke::new(1.0, theme.border_subtle))
                                                    .rounding(Rounding::same(4.0))
                                                    .inner_margin(Margin::symmetric(6.0, 1.5))
                                                    .show(ui, |ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(cmd.shortcut)
                                                                    .monospace()
                                                                    .small()
                                                                    .color(theme.muted),
                                                            )
                                                            .wrap_mode(TextWrapMode::Extend),
                                                        );
                                                    });
                                            },
                                        );
                                    }
                                });
                            })
                            .response
                            .interact(egui::Sense::click());

                        ui.ctx().data_mut(|d| d.insert_temp(row_id, resp.hovered()));
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            chosen = Some(cmd.action);
                        }
                    }
                });
        });

    if chosen.is_some() {
        state.palette_open = false;
        state.palette_query.clear();
    }

    chosen
}
