use crate::ui::theme::FrostedPalette;
use egui::{Context, RichText};

pub enum PaletteCommand {
    OpenFolder,
    OpenFiles,
    OpenZip,
    DryRun,
    PushNow,
    Fetch,
    PullRebase,
    StashPush,
    StashPop,
    ToggleConsole,
    ToggleTheme,
    OpenHistory,
    OpenSettings,
    OpenReleases,
    OpenAdmin,
}

pub fn show(
    ctx: &Context,
    open: &mut bool,
    query: &mut String,
    palette: &FrostedPalette,
) -> Option<PaletteCommand> {
    if !*open {
        return None;
    }

    let commands = [
        ("Open Folder", PaletteCommand::OpenFolder),
        ("Open Files", PaletteCommand::OpenFiles),
        ("Open ZIP Archive", PaletteCommand::OpenZip),
        ("Git: Push Now", PaletteCommand::PushNow),
        ("Git: Dry Run Push", PaletteCommand::DryRun),
        ("Git: Fetch All", PaletteCommand::Fetch),
        ("Git: Pull (Rebase)", PaletteCommand::PullRebase),
        ("Git: Stash Changes", PaletteCommand::StashPush),
        ("Git: Stash Pop", PaletteCommand::StashPop),
        ("View: Commit History", PaletteCommand::OpenHistory),
        ("View: Toggle CLI Console", PaletteCommand::ToggleConsole),
        ("View: PR / Releases", PaletteCommand::OpenReleases),
        ("View: Repo Admin", PaletteCommand::OpenAdmin),
        ("Preferences: Toggle Light/Dark Theme", PaletteCommand::ToggleTheme),
        ("Preferences: Settings & Token", PaletteCommand::OpenSettings),
    ];

    let mut chosen = None;
    let q = query.trim().to_lowercase();

    egui::Window::new("Command Palette")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size([440.0, 300.0])
        .anchor(egui::Align2::CENTER_TOP, [0.0, 64.0])
        .frame(
            egui::Frame::none()
                .fill(palette.surface_elevated)
                .stroke(egui::Stroke::new(1.0, palette.accent))
                .rounding(egui::Rounding::same(8.0))
                .inner_margin(egui::Margin::same(10.0)),
        )
        .show(ctx, |ui| {
            let input = ui.add(
                egui::TextEdit::singleline(query)
                    .hint_text("Type a command...")
                    .desired_width(f32::INFINITY),
            );
            input.request_focus();

            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                *open = false;
                query.clear();
            }

            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (label, cmd) in commands {
                    if !q.is_empty() && !label.to_lowercase().contains(&q) {
                        continue;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new(label).color(palette.text_primary))
                                .fill(egui::Color32::TRANSPARENT)
                                .stroke(egui::Stroke::NONE)
                                .min_size(egui::vec2(ui.available_width(), 26.0)),
                        )
                        .clicked()
                    {
                        chosen = Some(cmd);
                        *open = false;
                        query.clear();
                    }
                }
            });
        });

    chosen
}
