//! Multi-selection and import form for local Hunspell dictionaries.

use super::controls::setting_row;
use crate::spelling::DictionaryPreferences;
use crate::ui::commands::Command;
use crate::ui::constants::{SPACE_8, SPACE_16, SPACE_24};
use crate::ui::palette::Palette;
use crate::ui::settings_search::SettingsRow;
use crate::ui::spellcheck::{DictionaryAction, DictionaryDraft, DictionaryFile};
use crate::ui::view::SettingsView;
use crate::ui::widgets::popover_frame;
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
                crate::ui::widgets::ButtonStyle::PrimaryPill,
                Some(egui_material_icons::icons::ICON_ADD),
                palette,
            )
        })
        .inner;
    if add.clicked() {
        commands.push(Command::Dictionary(DictionaryAction::Open));
    }
    ui.add_space(SPACE_16);
    if settings.device.dictionaries.entries.is_empty() {
        ui.colored_label(
            palette.muted,
            crate::i18n::ui_text("No dictionaries added."),
        );
    }
    for (index, entry) in settings.device.dictionaries.entries.iter().enumerate() {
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
        .count();
    let label = match enabled {
        0 => "Select dictionaries".to_string(),
        1 => "1 dictionary selected".to_string(),
        count => format!("{count} dictionaries selected"),
    };
    let width = ui.available_width();
    ui.push_id(row.id, |ui| {
        crate::ui::widgets::select_popup(ui, &label, Some(width), palette, |ui| {
            for (index, entry) in dictionaries.entries.iter_mut().enumerate() {
                let source = &entry.source;
                let label = if source.code.is_empty() {
                    source.name.clone()
                } else {
                    format!("{} ({})", source.name, source.code)
                };
                ui.push_id(index, |ui| ui.checkbox(&mut entry.enabled, label));
            }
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
    let modal = egui::Modal::new(egui::Id::unique("import_dictionary"))
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.set_width(
                crate::ui::constants::DICTIONARY_DIALOG_WIDTH.min(
                    (ctx.viewport_rect().width() - 2.0 * crate::ui::constants::FORM_DIALOG_INSET)
                        .max(0.0),
                ),
            );
            let (heading, save) = if draft.entry.is_some() {
                ("Edit dictionary", "Save changes")
            } else {
                ("Add dictionary", "Add dictionary")
            };
            ui.heading(heading);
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
        });
    if modal.should_close() {
        commands.push(Command::Dictionary(DictionaryAction::Close));
    }
}

fn text_field(ui: &mut egui::Ui, label: &str, hint: &str, value: &mut String) -> bool {
    let label = ui.label(label);
    ui.add(
        crate::ui::widgets::text_field(value)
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
