//! Multi-selection and import form for local Hunspell dictionaries.

use super::controls::setting_row;
use crate::spelling::{DictionaryPreferences, bundled_dictionaries};
use crate::ui::commands::Command;
use crate::ui::constants::{SPACE_8, SPACE_16};
use crate::ui::palette::Palette;
use crate::ui::settings_search::SettingsRow;
use crate::ui::spellcheck::{DictionaryAction, DictionaryDraft, DictionaryFile};
use crate::ui::view::SettingsView;
use std::path::Path;

pub(in crate::ui::dialogs) fn render_dictionaries(
    ui: &mut egui::Ui,
    settings: &SettingsView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let add = ui
        .horizontal(|ui| {
            crate::ui::widgets::action_button(
                ui,
                &crate::i18n::ui_text("Add dictionary…"),
                crate::ui::widgets::ButtonStyle::Primary,
                Some(egui_material_icons::icons::ICON_ADD),
                palette,
            )
        })
        .inner;
    if add.clicked() {
        commands.push(Command::Dictionary(DictionaryAction::Open));
    }
    ui.add_space(SPACE_16);
    super::section_heading(ui, "Custom dictionaries", palette);
    if settings.device.dictionaries.entries.is_empty() {
        ui.colored_label(
            palette.muted,
            crate::i18n::ui_text("No dictionaries added."),
        );
    }
    let mut entries: Vec<usize> = (0..settings.device.dictionaries.entries.len()).collect();
    entries.sort_by(|&left, &right| {
        let dictionaries = &settings.device.dictionaries.entries;
        dictionaries[left]
            .source
            .name
            .to_lowercase()
            .cmp(&dictionaries[right].source.name.to_lowercase())
            .then_with(|| {
                dictionaries[left]
                    .source
                    .code
                    .cmp(&dictionaries[right].source.code)
            })
    });
    for index in entries {
        let entry = &settings.device.dictionaries.entries[index];
        ui.push_id(index, |ui| {
            let state = if entry.enabled { "Enabled" } else { "Disabled" };
            let description = if entry.source.code.is_empty() {
                state.to_owned()
            } else {
                format!("{} · {state}", entry.source.code)
            };
            setting_row(ui, &entry.source.name, &description, palette, |ui| {
                if crate::ui::widgets::action_button(
                    ui,
                    &crate::i18n::ui_text("Remove"),
                    crate::ui::widgets::ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::Dictionary(DictionaryAction::Remove(index)));
                }
                if crate::ui::widgets::action_button(
                    ui,
                    &crate::i18n::ui_text("Edit"),
                    crate::ui::widgets::ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::Dictionary(DictionaryAction::EditEntry(index)));
                }
            });
        });
    }
    ui.add_space(SPACE_16);
    super::section_heading(ui, "Bundled dictionaries", palette);
    for item in bundled_dictionaries() {
        ui.push_id(("bundled", &item.locale), |ui| {
            let mut enabled = settings.device.dictionaries.bundled_enabled(&item.locale);
            setting_row(ui, &item.name, &item.locale, palette, |ui| {
                if crate::ui::widgets::checkbox(
                    ui,
                    &mut enabled,
                    &crate::i18n::ui_text("Enabled"),
                    palette,
                )
                .changed()
                {
                    commands.push(Command::Dictionary(DictionaryAction::SetBundledEnabled(
                        item.locale.clone(),
                        enabled,
                    )));
                }
            });
        });
    }
    for error in [
        settings.status.as_deref(),
        settings.spelling_error.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        ui.colored_label(palette.danger, error);
    }
}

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
        .count()
        + bundled_dictionaries()
            .iter()
            .filter(|item| dictionaries.bundled_enabled(&item.locale))
            .count();
    let label = match enabled {
        0 => "Select dictionaries".to_string(),
        1 => "1 dictionary selected".to_string(),
        count => format!("{count} dictionaries selected"),
    };
    let width = ui.available_width();
    ui.push_id(row.id, |ui| {
        crate::ui::widgets::select_popup(ui, &label, Some(width), palette, |ui| {
            crate::ui::autoscroll::ScrollArea::vertical()
                .max_height(crate::ui::constants::DICTIONARY_PICKER_MAX_HEIGHT)
                .show(ui, |ui| {
                    let mut entries: Vec<usize> = (0..dictionaries.entries.len()).collect();
                    entries.sort_by(|&left, &right| {
                        dictionaries.entries[left]
                            .source
                            .name
                            .to_lowercase()
                            .cmp(&dictionaries.entries[right].source.name.to_lowercase())
                            .then_with(|| {
                                dictionaries.entries[left]
                                    .source
                                    .code
                                    .cmp(&dictionaries.entries[right].source.code)
                            })
                    });
                    for index in entries {
                        let entry = &mut dictionaries.entries[index];
                        let source = &entry.source;
                        let label = if source.code.is_empty() {
                            source.name.clone()
                        } else {
                            format!("{} ({})", source.name, source.code)
                        };
                        ui.push_id(index, |ui| {
                            crate::ui::widgets::checkbox(ui, &mut entry.enabled, &label, palette);
                        });
                    }
                    for item in bundled_dictionaries() {
                        let mut enabled = dictionaries.bundled_enabled(&item.locale);
                        let label = format!("{} ({})", item.name, item.locale);
                        ui.push_id(("bundled", &item.locale), |ui| {
                            if crate::ui::widgets::checkbox(ui, &mut enabled, &label, palette)
                                .changed()
                            {
                                dictionaries.set_bundled_enabled(&item.locale, enabled);
                            }
                        });
                    }
                });
            if crate::ui::widgets::action_button(
                ui,
                "Add dictionary…",
                crate::ui::widgets::ButtonStyle::Small,
                None,
                palette,
            )
            .clicked()
            {
                ui.close();
                commands.push(Command::Dictionary(DictionaryAction::Open));
            }
            if let Some(error) = error {
                ui.colored_label(palette.danger, error);
            }
        });
    });
}

pub(in crate::ui::dialogs) fn render_dictionary_dialog(
    ctx: &egui::Context,
    draft: &DictionaryDraft,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let mut draft = draft.clone();
    let modal = crate::ui::widgets::form_dialog(
        ctx,
        egui::Id::unique("import_dictionary"),
        crate::ui::constants::DICTIONARY_DIALOG_WIDTH,
        palette,
        |ui| {
            let (heading, save) = if draft.entry.is_some() {
                ("Edit dictionary", "Save changes")
            } else {
                ("Add dictionary", "Add dictionary")
            };
            ui.heading(heading);
            ui.add_space(SPACE_16);
            let edited_name = crate::ui::widgets::form_field(
                ui,
                "Language name",
                "English",
                &mut draft.name,
                f32::INFINITY,
                palette,
            )
            .changed();
            ui.add_space(SPACE_8);
            let edited_code = crate::ui::widgets::form_field(
                ui,
                "Language code",
                "en-us",
                &mut draft.code,
                f32::INFINITY,
                palette,
            )
            .changed();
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
                if crate::ui::widgets::action_button(
                    ui,
                    save,
                    crate::ui::widgets::ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::Dictionary(DictionaryAction::Save(draft)));
                }
                if crate::ui::widgets::action_button(
                    ui,
                    &crate::i18n::ui_text("Cancel"),
                    crate::ui::widgets::ButtonStyle::Small,
                    None,
                    palette,
                )
                .clicked()
                {
                    commands.push(Command::Dictionary(DictionaryAction::Close));
                }
            });
        },
    );
    if modal.should_close() {
        commands.push(Command::Dictionary(DictionaryAction::Close));
    }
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
            if crate::ui::widgets::action_button(
                ui,
                &crate::i18n::ui_text("Choose file…"),
                crate::ui::widgets::ButtonStyle::Small,
                None,
                palette,
            )
            .on_hover_text(title)
            .clicked()
            {
                commands.push(Command::Dictionary(DictionaryAction::Pick(file)));
            }
        },
    );
}
