//! Multi-selection and import form for local Hunspell dictionaries.

use super::controls::setting_row;
use crate::spelling::DictionaryPreferences;
use crate::ui::commands::Command;
use crate::ui::constants::{SPACE_8, SPACE_16, SPACE_24};
use crate::ui::palette::Palette;
use crate::ui::settings_search::SettingsRow;
use crate::ui::spellcheck::{DictionaryAction, DictionaryDraft, DictionaryFile};
use crate::ui::widgets::popover_frame;
use std::path::Path;

pub(super) fn render_dictionary_picker(
    ui: &mut egui::Ui,
    row: &SettingsRow,
    dictionaries: &mut DictionaryPreferences,
    error: Option<&str>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let enabled = dictionaries
        .entries
        .iter()
        .filter(|entry| entry.enabled)
        .count();
    let label = match enabled {
        0 => "Select dictionaries".to_string(),
        1 => "1 dictionary selected".to_string(),
        count => format!("{count} dictionaries selected"),
    };
    egui::ComboBox::from_id_salt(row.id)
        .selected_text(label)
        .width(ui.available_width())
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            for (index, entry) in dictionaries.entries.iter_mut().enumerate() {
                let source = &entry.source;
                let label = if source.code.is_empty() {
                    source.name.clone()
                } else {
                    format!("{} ({})", source.name, source.code)
                };
                ui.push_id(index, |ui| ui.checkbox(&mut entry.enabled, label));
            }
            if ui.button("Add dictionary…").clicked() {
                ui.close();
                commands.push(Command::Dictionary(DictionaryAction::Open));
            }
            if let Some(error) = error {
                ui.colored_label(palette.danger, error);
            }
        });
}

pub(in crate::ui::dialogs) fn render_dictionary_dialog(
    ctx: &egui::Context,
    draft: &DictionaryDraft,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let mut draft = draft.clone();
    let modal = egui::Modal::new(egui::Id::unique("import_dictionary"))
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.set_width(420.0_f32.min((ctx.viewport_rect().width() - 2.0 * SPACE_24).max(0.0)));
            ui.heading("Add dictionary");
            ui.add_space(SPACE_16);
            let edited_name = text_field(ui, "Language name", "English", &mut draft.name);
            ui.add_space(SPACE_8);
            let edited_code = text_field(ui, "Language code", "en-us", &mut draft.code);
            if edited_name || edited_code {
                draft.error = None;
                commands.push(Command::Dictionary(DictionaryAction::Edit(draft.clone())));
            }
            ui.add_space(SPACE_8);
            file_field(
                ui,
                "Affix file (.aff)",
                &draft.aff,
                DictionaryFile::Affix,
                palette,
                commands,
            );
            file_field(
                ui,
                "Word list (.dic)",
                &draft.dic,
                DictionaryFile::Words,
                palette,
                commands,
            );
            if let Some(error) = &draft.error {
                ui.colored_label(palette.danger, error);
            }
            ui.add_space(SPACE_16);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Add dictionary").clicked() {
                    commands.push(Command::Dictionary(DictionaryAction::Save(draft)));
                }
                if ui.button("Cancel").clicked() {
                    commands.push(Command::Dictionary(DictionaryAction::Close));
                }
            });
        });
    if modal.should_close() {
        commands.push(Command::Dictionary(DictionaryAction::Close));
    }
}

fn text_field(ui: &mut egui::Ui, label: &str, hint: &str, value: &mut String) -> bool {
    let label = ui.label(label);
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    )
    .labelled_by(label.id)
    .changed()
}

fn file_field(
    ui: &mut egui::Ui,
    title: &str,
    path: &Path,
    file: DictionaryFile,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let filename = path.file_name().map(|name| name.to_string_lossy());
    setting_row(
        ui,
        title,
        filename.as_deref().unwrap_or("No file selected"),
        palette,
        |ui| {
            if ui.button("Choose file…").on_hover_text(title).clicked() {
                commands.push(Command::Dictionary(DictionaryAction::Pick(file)));
            }
        },
    );
}
