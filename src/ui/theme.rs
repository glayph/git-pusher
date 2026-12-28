use crate::models::ThemeMode;
use egui::{Color32, Context, Rounding, Stroke, Visuals};

#[derive(Clone, Copy)]
pub struct FrostedPalette {
    pub bg_base: Color32,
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
        let a = opacity.clamp(120, 250);
        let a_card = a.saturating_add(15).min(255);
        match mode {
            ThemeMode::FrostedDark => Self {
                bg_base: Color32::from_rgba_unmultiplied(12, 16, 26, a.saturating_sub(25)),
                surface_glass: Color32::from_rgba_unmultiplied(20, 26, 40, a),
                surface_elevated: Color32::from_rgba_unmultiplied(28, 36, 56, a_card),
                border_subtle: Color32::from_rgba_unmultiplied(148, 163, 184, 48),
                text_primary: Color32::from_rgb(241, 245, 249),
                text_muted: Color32::from_rgb(148, 163, 184),
                accent: Color32::from_rgb(56, 189, 248),      // Crisp cyan glow
                accent_soft: Color32::from_rgba_unmultiplied(56, 189, 248, 38),
                success: Color32::from_rgb(52, 211, 153),
                warning: Color32::from_rgb(251, 191, 36),
                danger: Color32::from_rgb(248, 113, 113),
            },
            ThemeMode::FrostedLight => Self {
                bg_base: Color32::from_rgba_unmultiplied(238, 242, 248, a.saturating_sub(20)),
                surface_glass: Color32::from_rgba_unmultiplied(250, 252, 255, a),
                surface_elevated: Color32::from_rgba_unmultiplied(255, 255, 255, a_card),
                border_subtle: Color32::from_rgba_unmultiplied(100, 116, 139, 55),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_muted: Color32::from_rgb(71, 85, 105),
                accent: Color32::from_rgb(2, 132, 199),
                accent_soft: Color32::from_rgba_unmultiplied(2, 132, 199, 28),
                success: Color32::from_rgb(5, 150, 105),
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
    visuals.window_rounding = Rounding::same(12.0);
    visuals.window_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.menu_rounding = Rounding::same(10.0);

    visuals.widgets.noninteractive.bg_fill = p.surface_glass;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = p.surface_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = p.accent_soft;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(14.0);
    ctx.set_style(style);

    p
}

pub fn glass_frame(p: &FrostedPalette) -> egui::Frame {
    egui::Frame::none()
        .fill(p.surface_glass)
        .stroke(Stroke::new(1.0, p.border_subtle))
        .rounding(Rounding::same(12.0))
        .inner_margin(egui::Margin::same(12.0))
}
