use crate::models::{FileEntry, FileStatus, ThemeMode};
use egui::{Color32, Context, Rounding, Stroke, Visuals};

#[derive(Clone, Copy)]
pub struct FrostedPalette {
    pub bg_base: Color32,
    pub activity_bar: Color32,
    pub surface_glass: Color32,
    pub surface_elevated: Color32,
    pub border_subtle: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
}

impl FrostedPalette {
    pub fn from_mode(mode: &ThemeMode, opacity: u8) -> Self {
        let a = opacity.clamp(140, 250);
        let a_bar = a.saturating_add(10).min(255);
        match mode {
            // Inspired by VS Code Dark Modern + Frosted Glass
            ThemeMode::FrostedDark => Self {
                bg_base: Color32::from_rgba_unmultiplied(24, 24, 27, a.saturating_sub(20)),
                activity_bar: Color32::from_rgba_unmultiplied(20, 20, 23, a_bar),
                surface_glass: Color32::from_rgba_unmultiplied(30, 30, 34, a),
                surface_elevated: Color32::from_rgba_unmultiplied(39, 39, 44, a_bar),
                border_subtle: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                text_primary: Color32::from_rgb(228, 228, 231),
                text_muted: Color32::from_rgb(138, 138, 147),
                accent: Color32::from_rgb(56, 189, 248),
                accent_soft: Color32::from_rgba_unmultiplied(56, 189, 248, 34),
                success: Color32::from_rgb(74, 222, 128),
                warning: Color32::from_rgb(251, 191, 36),
                danger: Color32::from_rgb(248, 113, 113),
            },
            ThemeMode::FrostedLight => Self {
                bg_base: Color32::from_rgba_unmultiplied(243, 243, 245, a.saturating_sub(15)),
                activity_bar: Color32::from_rgba_unmultiplied(235, 235, 238, a_bar),
                surface_glass: Color32::from_rgba_unmultiplied(249, 249, 251, a),
                surface_elevated: Color32::from_rgba_unmultiplied(255, 255, 255, a_bar),
                border_subtle: Color32::from_rgba_unmultiplied(15, 23, 42, 28),
                text_primary: Color32::from_rgb(24, 24, 27),
                text_muted: Color32::from_rgb(113, 113, 122),
                accent: Color32::from_rgb(2, 132, 199),
                accent_soft: Color32::from_rgba_unmultiplied(2, 132, 199, 26),
                success: Color32::from_rgb(22, 163, 74),
                warning: Color32::from_rgb(217, 119, 6),
                danger: Color32::from_rgb(220, 38, 38),
            },
        }
    }
}

pub fn apply_frosted_theme(ctx: &Context, mode: &ThemeMode, opacity: u8) -> FrostedPalette {
    let p = FrostedPalette::from_mode(mode, opacity);
    let mut visuals = match mode {
        ThemeMode::FrostedDark => Visuals::dark(),
        ThemeMode::FrostedLight => Visuals::light(),
    };

    visuals.window_fill = p.surface_elevated;
    visuals.panel_fill = p.bg_base;
    visuals.extreme_bg_color = p.bg_base;
    visuals.faint_bg_color = p.surface_glass;
    visuals.window_rounding = Rounding::same(8.0);
    visuals.window_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.menu_rounding = Rounding::same(6.0);

    visuals.widgets.noninteractive.bg_fill = p.surface_glass;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.noninteractive.rounding = Rounding::same(5.0);

    visuals.widgets.inactive.bg_fill = p.surface_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.rounding = Rounding::same(5.0);

    visuals.widgets.hovered.bg_fill = p.accent_soft;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.rounding = Rounding::same(5.0);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(5.0);

    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(10.0);
    ctx.set_style(style);

    p
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn suggest_commit_message(files: &[FileEntry]) -> String {
    let selected: Vec<&FileEntry> = files.iter().filter(|f| f.selected).collect();
    if selected.is_empty() {
        return "chore: update".to_string();
    }
    let added = selected
        .iter()
        .filter(|f| matches!(f.status, FileStatus::Added | FileStatus::Untracked))
        .count();
    let modified = selected
        .iter()
        .filter(|f| f.status == FileStatus::Modified)
        .count();
    let deleted = selected
        .iter()
        .filter(|f| f.status == FileStatus::Deleted)
        .count();

    if selected.len() == 1 {
        let name = &selected[0].rel_path;
        let prefix = match selected[0].status {
            FileStatus::Added | FileStatus::Untracked => "feat: add",
            FileStatus::Deleted => "chore: remove",
            _ => "update:",
        };
        return format!("{prefix} {name}");
    }

    let mut parts = Vec::new();
    if added > 0 {
        parts.push(format!("add {added}"));
    }
    if modified > 0 {
        parts.push(format!("update {modified}"));
    }
    if deleted > 0 {
        parts.push(format!("remove {deleted}"));
    }
    if parts.is_empty() {
        format!("chore: sync {} files", selected.len())
    } else {
        format!("chore: {} files", parts.join(", "))
    }
}
