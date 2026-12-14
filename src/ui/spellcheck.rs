//! Connects the local spelling engine to desktop dictionaries and text edits.

use crate::spelling::SpellChecker;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) fn load(paths: &BTreeMap<PathBuf, bool>) -> (SpellChecker, Option<String>) {
    let mut checker = SpellChecker::default();
    let mut failures = Vec::new();
    for (path, _) in paths.iter().filter(|(_, enabled)| **enabled) {
        let result = read_dictionary(path).and_then(|aff| {
            let dic = read_dictionary(&path.with_extension("dic"))?;
            checker.add(&aff, &dic)
        });
        if let Err(error) = result {
            failures.push(format!("{}: {error}", path.display()));
        }
    }
    let error = (!failures.is_empty()).then(|| failures.join("\n"));
    (checker, error)
}

fn read_dictionary(path: &Path) -> Result<String, String> {
    use std::io::Read;
    const MAX_BYTES: u64 = 32 * 1024 * 1024;
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut contents = String::new();
    file.take(MAX_BYTES + 1)
        .read_to_string(&mut contents)
        .map_err(|error| error.to_string())?;
    if contents.len() as u64 > MAX_BYTES {
        return Err("Dictionary exceeds 32 MiB.".into());
    }
    Ok(contents)
}

#[derive(Clone)]
struct CheckedText {
    engine: Arc<SpellChecker>,
    text: String,
    errors: Arc<Vec<Range<usize>>>,
}

pub(super) fn mark_and_suggest(
    ui: &egui::Ui,
    output: &mut egui::text_edit::TextEditOutput,
    text: &mut String,
    checker: &Arc<SpellChecker>,
    color: egui::Color32,
) {
    if checker.is_empty()
        || (!output.response.has_focus()
            && !output.response.hovered()
            && !output.response.context_menu_opened())
    {
        return;
    }
    let key = output.response.id.with("spelling");
    let cached = ui.data(|data| data.get_temp::<CheckedText>(key));
    let errors = match cached {
        Some(cached) if Arc::ptr_eq(checker, &cached.engine) && cached.text == *text => {
            cached.errors
        }
        _ => {
            let errors = Arc::new(checker.errors(text));
            ui.data_mut(|data| {
                data.insert_temp(
                    key,
                    CheckedText {
                        engine: Arc::clone(checker),
                        text: text.clone(),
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
        .char_indices()
        .map(|(offset, _)| offset)
        .collect::<Vec<_>>();
    positions.push(text.len());
    let painter = ui.painter().with_clip_rect(output.text_clip_rect);
    for range in errors.iter() {
        let start = positions.partition_point(|offset| *offset < range.start);
        let end = positions.partition_point(|offset| *offset < range.end);
        for rect in super::render::selection_rects(&output.galley, start, end) {
            let rect = rect.translate(output.galley_pos.to_vec2());
            painter.line_segment(
                [rect.left_bottom(), rect.right_bottom()],
                egui::Stroke::new(1.0, color),
            );
        }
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
        let offset = positions.get(index).copied().unwrap_or(text.len());
        let range = errors.iter().find(|range| range.contains(&offset)).cloned();
        ui.data_mut(|data| {
            data.insert_temp(
                target,
                range.map(|range| (range.clone(), text[range].to_string())),
            )
        });
    }
    let Some((range, word)) = ui
        .data(|data| data.get_temp::<Option<(Range<usize>, String)>>(target))
        .flatten()
    else {
        return;
    };
    if text.get(range.clone()) != Some(word.as_str()) {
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
        text.replace_range(range, &replacement);
        output.response.mark_changed();
    }
}
