//! File and folder imports from workspace settings.

use crate::ui::commands::Command;
use crate::ui::imports::ImportSource;
use crate::ui::palette::Palette;
use crate::ui::view::SettingsView;

pub(in crate::ui::dialogs) fn render_import(
    ui: &mut egui::Ui,
    settings: &SettingsView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let id = ui.scope_id().with("import_completed_tab");
    let mut completed = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(id).unwrap_or_default());
    crate::ui::widgets::tab_strip(ui, |ui| {
        for (value, label) in [(false, "Import files"), (true, "Completed")] {
            if crate::ui::widgets::tab_button(
                ui,
                &crate::i18n::ui_text(label),
                completed == value,
                None,
                palette,
            )
            .clicked()
            {
                completed = value;
            }
        }
    });
    ui.ctx().data_mut(|data| data.insert_temp(id, completed));
    ui.separator();
    if let Some(status) = &settings.status {
        ui.colored_label(palette.text, status);
    }
    if completed {
        if settings.imported_batches.is_empty() {
            ui.colored_label(palette.muted, "No imports completed in this session.");
        }
        for (index, pages) in settings.imported_batches.iter().enumerate().rev() {
            ui.label(format!("Import {} · {pages} page(s)", index + 1));
        }
        return;
    }
    ui.add_enabled_ui(!settings.importing, |ui| {
        let target = egui::Frame::NONE
            .fill(palette.hover)
            .stroke(egui::Stroke::new(1.0, palette.accent))
            .corner_radius(8.0)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong(crate::i18n::ui_text("Drop documents here"));
                ui.label("ZIP, CSV, Markdown, text, HTML, PDF, Word or EPUB");
                ui.horizontal_wrapped(|ui| {
                    if crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Choose files…"),
                        crate::ui::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::ImportWorkspace(ImportSource::Files));
                    }
                    if crate::ui::widgets::action_button(
                        ui,
                        &crate::i18n::ui_text("Choose exported folder…"),
                        crate::ui::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::ImportWorkspace(ImportSource::Folder));
                    }
                });
            });
        let dropped = ui.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        if !settings.importing
            && !dropped.is_empty()
            && ui.input(|input| {
                input
                    .pointer
                    .hover_pos()
                    .is_none_or(|pos| target.response.rect.contains(pos))
            })
        {
            commands.push(Command::ImportWorkspace(ImportSource::Dropped(dropped)));
        }
    });
    ui.add_space(crate::ui::constants::SPACE_12);
    ui.colored_label(palette.muted, crate::i18n::ui_text("The importer creates pages from text and preserves the hierarchy of exported folders and ZIP files."));
    if settings.importing {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Reading documents…");
        });
    }
}
