use crate::models::{AppConfig, ThemeMode};
use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText};

pub struct SettingsAction {
    pub verify_token: Option<String>,
    pub save_config: bool,
    pub disconnect_account: bool,
}

pub fn show(
    ctx: &Context,
    open: &mut bool,
    cfg: &mut AppConfig,
    token_input: &mut String,
    token_status: &str,
    verifying: bool,
    palette: &FrostedPalette,
) -> SettingsAction {
    let mut action = SettingsAction {
        verify_token: None,
        save_config: false,
        disconnect_account: false,
    };

    if !*open {
        return action;
    }

    egui::Window::new("Settings & GitHub Connection")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .default_width(500.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.heading(RichText::new("GitHub API Token").color(palette.accent));
            ui.label(
                RichText::new("Stored securely in your OS Keychain (never saved in plain text).")
                    .small()
                    .color(palette.text_muted),
            );
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(token_input)
                        .password(true)
                        .hint_text("ghp_... or github_pat_...")
                        .desired_width(330.0),
                );
                let btn = ui.add_enabled(!verifying && !token_input.trim().is_empty(), egui::Button::new("Connect"));
                if btn.clicked() {
                    action.verify_token = Some(token_input.trim().to_string());
                }
            });

            if !token_status.is_empty() {
                let color = if token_status.to_lowercase().contains("fail")
                    || token_status.to_lowercase().contains("error")
                {
                    palette.danger
                } else {
                    palette.success
                };
                ui.label(RichText::new(token_status).small().color(color));
            }

            if let Some(acc) = cfg.accounts.first() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Connected: @{}", acc.username)).strong());
                    for scope in &acc.scopes {
                        ui.label(
                            RichText::new(format!("[{scope}]"))
                                .small()
                                .color(palette.accent),
                        );
                    }
                    if ui.small_button("Disconnect").clicked() {
                        action.disconnect_account = true;
                    }
                });
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            ui.heading(RichText::new("Git Defaults & Safety").color(palette.accent));
            egui::Grid::new("settings_defaults_grid")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Author Name:");
                    ui.text_edit_singleline(&mut cfg.default_author_name);
                    ui.end_row();

                    ui.label("Author Email:");
                    ui.text_edit_singleline(&mut cfg.default_author_email);
                    ui.end_row();

                    ui.label("Default Branch:");
                    ui.text_edit_singleline(&mut cfg.default_branch);
                    ui.end_row();
                });

            ui.checkbox(&mut cfg.flatten_zip_root, "Flatten single root folder inside .zip archives");
            ui.checkbox(&mut cfg.scan_secrets_before_push, "Scan for secrets (.env, tokens, keys) before push");

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);

            ui.heading(RichText::new("Appearance (Frosted Glass)").color(palette.accent));
            ui.horizontal(|ui| {
                ui.radio_value(&mut cfg.theme, ThemeMode::FrostedDark, "Frosted Dark");
                ui.radio_value(&mut cfg.theme, ThemeMode::FrostedLight, "Frosted Light");
            });
            ui.horizontal(|ui| {
                ui.label("Glass Opacity:");
                ui.add(egui::Slider::new(&mut cfg.frosted_opacity, 130..=250));
            });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Save Preferences").clicked() {
                    action.save_config = true;
                }
            });
        });

    action
}
