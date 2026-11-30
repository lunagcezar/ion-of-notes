//! Shared searchable emoji grid, used by the page-icon picker and inline
//! reactions (DRY, spec-158).
//!
//! The base catalog is extended at runtime with gender and skin-tone variants
//! so the grid offers the same kind of choices as a system emoji keyboard
//! without duplicating hundreds of static rows (spec-163).

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{CornerRadius, Sense, Vec2};

use super::constants::{
    ICON_PICKER_COLUMNS, ICON_PICKER_ROW_HEIGHT, PICKER_CELL_GAP, PICKER_CELL_HEIGHT,
    PICKER_CELL_WIDTH, PICKER_EMOJI_SIZE,
};
use super::icon_catalog::{EMOJI, catalog_matches_normalized};
use super::palette::Palette;

/// One row in the rendered emoji grid, possibly a generated variant.
#[derive(Clone)]
struct GridEmoji {
    glyph: String,
    name: String,
    keywords: String,
}

/// Hand/people emoji that support the Unicode skin-tone modifiers.
const SKIN_TONE_BASES: &[(&str, &str)] = &[
    ("👋", "waving hand"),
    ("🤚", "raised back of hand"),
    ("🖐️", "hand with fingers splayed"),
    ("✋", "raised hand"),
    ("🖖", "vulcan salute"),
    ("👌", "ok hand"),
    ("🤌", "pinched fingers"),
    ("🤏", "pinching hand"),
    ("✌️", "victory hand"),
    ("🤞", "crossed fingers"),
    ("🤟", "love-you gesture"),
    ("🤘", "sign of the horns"),
    ("🤙", "call me hand"),
    ("👈", "backhand index pointing left"),
    ("👉", "backhand index pointing right"),
    ("👆", "backhand index pointing up"),
    ("👇", "backhand index pointing down"),
    ("☝️", "index pointing up"),
    ("👍", "thumbs up"),
    ("👎", "thumbs down"),
    ("✊", "raised fist"),
    ("👊", "oncoming fist"),
    ("🤛", "left-facing fist"),
    ("🤜", "right-facing fist"),
    ("👏", "clapping hands"),
    ("🙌", "raising hands"),
    ("👐", "open hands"),
    ("🤲", "palms up together"),
    ("🤝", "handshake"),
    ("🙏", "folded hands"),
    ("💪", "flexed biceps"),
    ("🧑", "person"),
    ("👨", "man"),
    ("👩", "woman"),
    ("👶", "baby"),
    ("🧒", "child"),
    ("👦", "boy"),
    ("👧", "girl"),
    ("🧓", "older person"),
    ("👴", "old man"),
    ("👵", "old woman"),
    ("🙋", "person raising hand"),
    ("🙅", "person gesturing no"),
    ("🙆", "person gesturing ok"),
    ("💁", "person tipping hand"),
    ("🙇", "person bowing"),
    ("🤦", "person facepalming"),
    ("🤷", "person shrugging"),
    ("👱", "person blond hair"),
    ("👳", "person wearing turban"),
    ("🤵", "person in tuxedo"),
    ("👰", "person with veil"),
    ("🧜", "merperson"),
    ("💃", "woman dancing"),
    ("🕺", "man dancing"),
];

const SKIN_TONES: &[(&str, &str)] = &[
    ("🏻", "light skin tone"),
    ("🏼", "medium-light skin tone"),
    ("🏽", "medium skin tone"),
    ("🏾", "medium-dark skin tone"),
    ("🏿", "dark skin tone"),
];

/// Gender variants that are meaningful enough to list next to their neutral
/// role. Each entry is the complete ZWJ sequence and its searchable name.
const GENDER_VARIANTS: &[(&str, &str)] = &[
    ("🏃‍♂️", "man running"),
    ("🏃‍♀️", "woman running"),
    ("🚶‍♂️", "man walking"),
    ("🚶‍♀️", "woman walking"),
    ("🧍‍♂️", "man standing"),
    ("🧍‍♀️", "woman standing"),
    ("🧎‍♂️", "man kneeling"),
    ("🧎‍♀️", "woman kneeling"),
    ("🏋️‍♂️", "man lifting weights"),
    ("🏋️‍♀️", "woman lifting weights"),
    ("🚴‍♂️", "man biking"),
    ("🚴‍♀️", "woman biking"),
    ("🏊‍♂️", "man swimming"),
    ("🏊‍♀️", "woman swimming"),
    ("🏄‍♂️", "man surfing"),
    ("🏄‍♀️", "woman surfing"),
    ("🚣‍♂️", "man rowing"),
    ("🚣‍♀️", "woman rowing"),
    ("🏌️‍♂️", "man golfing"),
    ("🏌️‍♀️", "woman golfing"),
    ("🤸‍♂️", "man cartwheeling"),
    ("🤸‍♀️", "woman cartwheeling"),
    ("🧖‍♂️", "man in steamy room"),
    ("🧖‍♀️", "woman in steamy room"),
    ("🧗‍♂️", "man climbing"),
    ("🧗‍♀️", "woman climbing"),
    ("🙋‍♂️", "man raising hand"),
    ("🙋‍♀️", "woman raising hand"),
    ("🙅‍♂️", "man gesturing no"),
    ("🙅‍♀️", "woman gesturing no"),
    ("🙆‍♂️", "man gesturing ok"),
    ("🙆‍♀️", "woman gesturing ok"),
    ("💁‍♂️", "man tipping hand"),
    ("💁‍♀️", "woman tipping hand"),
    ("🙇‍♂️", "man bowing"),
    ("🙇‍♀️", "woman bowing"),
    ("🤦‍♂️", "man facepalming"),
    ("🤦‍♀️", "woman facepalming"),
    ("🤷‍♂️", "man shrugging"),
    ("🤷‍♀️", "woman shrugging"),
    ("👱‍♂️", "man blond hair"),
    ("👱‍♀️", "woman blond hair"),
    ("👳‍♂️", "man wearing turban"),
    ("👳‍♀️", "woman wearing turban"),
    ("🤵‍♂️", "man in tuxedo"),
    ("🤵‍♀️", "woman in tuxedo"),
    ("👰‍♂️", "man with veil"),
    ("👰‍♀️", "woman with veil"),
    ("🧜‍♂️", "merman"),
    ("🧜‍♀️", "mermaid"),
];

/// All generated skin-tone and gender variants as `(glyph, name)` pairs.
///
/// Kept public so the catalog policy test can prove the variations exist
/// without duplicating the tables.
pub fn emoji_variants() -> Vec<(String, String)> {
    let mut variants = Vec::with_capacity(GENDER_VARIANTS.len() + SKIN_TONE_BASES.len() * 5);
    for (glyph, name) in GENDER_VARIANTS {
        variants.push(((*glyph).to_string(), (*name).to_string()));
    }
    for (base, base_name) in SKIN_TONE_BASES {
        for (modifier, tone_name) in SKIN_TONES {
            variants.push((
                format!("{base}{modifier}"),
                format!("{base_name} {tone_name}"),
            ));
        }
    }
    variants
}

fn variant(glyph: impl Into<String>, name: impl Into<String>) -> GridEmoji {
    let name = name.into();
    GridEmoji {
        keywords: format!("{name} gender variation skin tone"),
        glyph: glyph.into(),
        name,
    }
}

/// Variants grouped by the glyph they extend, so the grid shows them right
/// after the base emoji instead of in a far-away block at the end.
fn variants_by_base() -> BTreeMap<&'static str, Vec<GridEmoji>> {
    let mut by_base: BTreeMap<&'static str, Vec<GridEmoji>> = BTreeMap::new();
    for (glyph, name) in GENDER_VARIANTS {
        // The base is the part before the first zero-width joiner, e.g.
        // "🏃‍♂️" -> "🏃" and "🏋️‍♂️" -> "🏋️".
        let base = glyph.split('\u{200D}').next().unwrap_or(glyph);
        by_base
            .entry(base)
            .or_default()
            .push(variant(*glyph, *name));
    }
    for (base, base_name) in SKIN_TONE_BASES {
        for (modifier, tone_name) in SKIN_TONES {
            by_base.entry(base).or_default().push(variant(
                format!("{base}{modifier}"),
                format!("{base_name} {tone_name}"),
            ));
        }
    }
    by_base
}

fn grid_entries(ctx: &egui::Context) -> Arc<Vec<GridEmoji>> {
    let id = egui::Id::unique("emoji_grid_entries");
    if let Some(cached) = ctx.data(|data| data.get_temp::<Arc<Vec<GridEmoji>>>(id)) {
        return cached;
    }
    let mut by_base = variants_by_base();
    let mut entries = Vec::with_capacity(EMOJI.len() + 400);
    for entry in EMOJI {
        entries.push(GridEmoji {
            glyph: entry.glyph.to_string(),
            name: entry.name.to_string(),
            keywords: entry.keywords.to_string(),
        });
        if let Some(variants) = by_base.remove(entry.glyph) {
            entries.extend(variants);
        }
    }
    // A base missing from the static catalog still contributes its variants.
    for (_, variants) in by_base {
        entries.extend(variants);
    }
    let entries = Arc::new(entries);
    ctx.data_mut(|data| data.insert_temp(id, Arc::clone(&entries)));
    entries
}

/// Paint a scrollable emoji grid and return the glyph the user clicked.
pub(super) fn emoji_grid(
    ui: &mut egui::Ui,
    query: &str,
    selected: Option<&str>,
    palette: &Palette,
    max_height: f32,
) -> Option<String> {
    let entries = grid_entries(ui.ctx());
    let normalized = query.trim().to_lowercase();
    let indices: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| catalog_matches_normalized(&entry.name, &entry.keywords, &normalized))
        .map(|(index, _)| index)
        .collect();
    if indices.is_empty() {
        return None;
    }
    let rows = indices.len().div_ceil(ICON_PICKER_COLUMNS);
    let mut picked = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(max_height)
        .show_rows(ui, ICON_PICKER_ROW_HEIGHT, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(PICKER_CELL_GAP);
                    for column in 0..ICON_PICKER_COLUMNS {
                        let slot = row * ICON_PICKER_COLUMNS + column;
                        let Some(&index) = indices.get(slot) else {
                            break;
                        };
                        let entry = &entries[index];
                        let is_selected = selected == Some(entry.glyph.as_str());
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(PICKER_CELL_WIDTH, PICKER_CELL_HEIGHT),
                            Sense::click(),
                        );
                        if is_selected {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(5), palette.selected);
                        } else if response.hovered() {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(5), palette.hover);
                        }
                        super::icons::draw_glyph_centered(
                            ui.painter(),
                            rect,
                            &entry.glyph,
                            PICKER_EMOJI_SIZE,
                            palette.text,
                        );
                        if response.clicked() {
                            picked = Some(entry.glyph.clone());
                        }
                        response.on_hover_text(&entry.name);
                    }
                });
            }
        });
    picked
}
