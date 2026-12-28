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

    egui::Window::new("Settings")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .default_width(440.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label(RichText::new("GITHUB TOKEN").strong().small().color(palette.text_muted));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(token_input)
                        .password(true)
                        .hint_text("ghp_... / github_pat_...")
                        .desired_width(300.0),
                );
                if ui
                    .add_enabled(!verifying && !token_input.trim().is_empty(), egui::Button::new("Connect"))
                    .clicked()
                {
                    action.verify_token = Some(token_input.trim().to_string());
                }
            });

            if !token_status.is_empty() {
                let color = if token_status.to_lowercase().contains("error")
                    || token_status.to_lowercase().contains("fail")
                {
                    palette.danger
                } else {
                    palette.success
                };
                ui.label(RichText::new(token_status).small().color(color));
            }

            if let Some(acc) = cfg.accounts.first() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("@{}", acc.username)).strong());
                    for s in &acc.scopes {
                        ui.label(RichText::new(s).monospace().small().color(palette.accent));
                    }
                    if ui.small_button("Disconnect").clicked() {
                        action.disconnect_account = true;
                    }
                });
            }

            ui.separator();
            egui::Grid::new("set_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("Author");
                ui.text_edit_singleline(&mut cfg.default_author_name);
                ui.end_row();
                ui.label("Email");
                ui.text_edit_singleline(&mut cfg.default_author_email);
                ui.end_row();
                ui.label("Branch");
                ui.text_edit_singleline(&mut cfg.default_branch);
                ui.end_row();
            });

            ui.checkbox(&mut cfg.flatten_zip_root, "Flatten single root folder in ZIP");
            ui.checkbox(&mut cfg.scan_secrets_before_push, "Secret scan before push");

            ui.separator();
            ui.horizontal(|ui| {
                ui.radio_value(&mut cfg.theme, ThemeMode::FrostedDark, "Dark");
                ui.radio_value(&mut cfg.theme, ThemeMode::FrostedLight, "Light");
                ui.add(egui::Slider::new(&mut cfg.frosted_opacity, 140..=250));
            });

            if ui.button("Save").clicked() {
                action.save_config = true;
            }
        });

    action
}
