#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod models;
mod ui;

use app::GitPushApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GitPush Studio")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([920.0, 620.0])
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "GitPush Studio",
        native_options,
        Box::new(|cc| {
            // Apply OS-level frosted glass / vibrancy where supported.
            #[cfg(target_os = "windows")]
            {
                let _ = window_vibrancy::apply_mica(cc, Some(true))
                    .or_else(|_| window_vibrancy::apply_acrylic(cc, Some((16, 20, 30, 180))));
            }
            #[cfg(target_os = "macos")]
            {
                let _ = window_vibrancy::apply_vibrancy(
                    cc,
                    window_vibrancy::NSVisualEffectMaterial::HudWindow,
                    None,
                    Some(12.0),
                );
            }

            Ok(Box::new(GitPushApp::new(cc)))
        }),
    )
}
