#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod models;
mod view;

use app::GitPushApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GitPush Studio")
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([880.0, 540.0]),
        ..Default::default()
    };

    eframe::run_native(
        "GitPush Studio",
        native_options,
        Box::new(|cc| Ok(Box::new(GitPushApp::new(cc)))),
    )
}
