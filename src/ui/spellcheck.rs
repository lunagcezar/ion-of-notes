//! Connects the local spelling engine to desktop dictionaries and text edits.

use crate::spelling::SpellChecker;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub(super) struct DictionaryDraft {
    pub entry: Option<usize>,
    pub name: String,
    pub code: String,
    pub aff: PathBuf,
    pub dic: PathBuf,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum DictionaryFile {
    Affix,
    Words,
}

impl DictionaryFile {
    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Affix => "aff",
            Self::Words => "dic",
        }
    }

    pub(super) fn path(self, draft: &mut DictionaryDraft) -> &mut PathBuf {
        match self {
            Self::Affix => &mut draft.aff,
            Self::Words => &mut draft.dic,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum DictionaryAction {
    Open,
    EditEntry(usize),
    Remove(usize),
    SetBundledEnabled(String, bool),
    Close,
    Edit(DictionaryDraft),
    Pick(DictionaryFile),
    Save(DictionaryDraft),
}

#[derive(Clone)]
struct CheckedText {
    engine: Arc<SpellChecker>,
    text: String,
    errors: Arc<Vec<Range<usize>>>,
}

/// Paint spelling marks in a text editor and offer replacements when editable.
pub fn mark_and_suggest(
    ui: &egui::Ui,
    output: &mut egui::text_edit::TextEditOutput,
    text: &mut dyn egui::TextBuffer,
    checker: &Arc<SpellChecker>,
    color: egui::Color32,
    editable: bool,
) {
    if checker.is_empty()
        || (!ui.is_rect_visible(output.text_clip_rect) && !output.response.context_menu_opened())
    {
        return;
    }
    let key = output.response.id.with("spelling");
    let cached = ui.data(|data| data.get_temp::<CheckedText>(key));
    let errors = match cached {
        Some(cached) if Arc::ptr_eq(checker, &cached.engine) && cached.text == text.as_str() => {
            cached.errors
        }
        _ => {
            let errors = Arc::new(checker.errors(text.as_str()));
            ui.data_mut(|data| {
                data.insert_temp(
                    key,
                    CheckedText {
                        engine: Arc::clone(checker),
                        text: text.as_str().to_owned(),
                        errors: errors.clone(),
                    },
                )
            });
            errors
        }
    };
    if errors.is_empty() {
        return;
    }
    let mut positions = text
        .as_str()
        .char_indices()
        .map(|(offset, _)| offset)
        .collect::<Vec<_>>();
    positions.push(text.as_str().len());
    let painter = ui.painter().with_clip_rect(output.text_clip_rect);
    for range in errors.iter() {
        let start = positions.partition_point(|offset| *offset < range.start);
        let end = positions.partition_point(|offset| *offset < range.end);
        for rect in super::render::selection_rects(&output.galley, start, end) {
            let rect = rect.translate(output.galley_pos.to_vec2());
            // Keep the underline inside the row; the row bottom coincides with
            // the text clip rect, which would clip a line drawn on the edge.
            let underline_y = rect.bottom() - 1.0;
            painter.line_segment(
                [
                    egui::pos2(rect.left(), underline_y),
                    egui::pos2(rect.right(), underline_y),
                ],
                egui::Stroke::new(1.0, color),
            );
        }
    }

    if !editable {
        return;
    }
    let target = key.with("target");
    if output.response.secondary_clicked()
        && let Some(pointer) = output.response.interact_pointer_pos()
    {
        let index = output
            .galley
            .cursor_from_pos(pointer - output.galley_pos)
            .index
            .0;
        let offset = positions.get(index).copied().unwrap_or(text.as_str().len());
        let range = errors.iter().find(|range| range.contains(&offset)).cloned();
        ui.data_mut(|data| {
            data.insert_temp(
                target,
                range.map(|range| (range.clone(), text.as_str()[range].to_string())),
            )
        });
    }
    let Some((range, word)) = ui
        .data(|data| data.get_temp::<Option<(Range<usize>, String)>>(target))
        .flatten()
    else {
        return;
    };
    if text.as_str().get(range.clone()) != Some(word.as_str()) {
        return;
    }
    let mut replacement = None;
    output.response.context_menu(|ui| {
        let suggestions = checker.suggestions(&word);
        if suggestions.is_empty() {
            ui.label("No spelling suggestions");
        }
        for suggestion in suggestions {
            if ui.button(&suggestion).clicked() {
                ui.close();
                replacement = Some(suggestion);
                break;
            }
        }
    });
    if let Some(replacement) = replacement {
        let start =
            egui::text::CharIndex(positions.partition_point(|offset| *offset < range.start));
        let end = egui::text::CharIndex(positions.partition_point(|offset| *offset < range.end));
        text.delete_char_range(start..end);
        text.insert_text(&replacement, start);
        output.response.mark_changed();
    }
}
