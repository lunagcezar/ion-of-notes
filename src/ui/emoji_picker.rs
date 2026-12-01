//! Shared searchable emoji grid, used by the page-icon picker and inline
//! reactions (DRY, spec-158).
//!
//! The base catalog is extended at runtime with gender and skin-tone variants
//! so the grid offers the same kind of choices as a system emoji keyboard
//! without duplicating hundreds of static rows (spec-163).

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Sense, Vec2};
use egui_material_icons::icons;

use super::constants::{
    FONT_CAPTION, FONT_ROW, ICON_PICKER_COLUMNS, ICON_PICKER_ROW_HEIGHT, PICKER_CELL_GAP,
    PICKER_CELL_HEIGHT, PICKER_CELL_WIDTH, PICKER_EMOJI_SIZE, PICKER_FILTER_HEIGHT, ROW_RADIUS,
    SPACE_4, SPACE_6, SPACE_8, SPACE_12, SPACE_24,
};
use super::emoji_categories::{EmojiCategory, category_for_parts, localized_name_parts};
use super::icon_catalog::{EMOJI, catalog_matches_normalized};
use super::icons::draw_material_icon;
use super::palette::Palette;
use crate::model::ImageAsset;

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
/// The rounded search field shared by the page-icon picker and the comment
/// reaction menu (one component, one look).
pub(super) fn filter_field(
    ui: &mut egui::Ui,
    query: &mut String,
    hint: &str,
    width: f32,
    palette: &Palette,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, PICKER_FILTER_HEIGHT), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(ROW_RADIUS), palette.hover);
    let mut changed = ui
        .put(
            rect,
            egui::TextEdit::singleline(query)
                .frame(egui::Frame::NONE)
                .font(FontId::proportional(FONT_ROW))
                .hint_text(hint)
                .margin(egui::Margin {
                    left: SPACE_8 as i8,
                    right: SPACE_24 as i8,
                    top: 0,
                    bottom: 0,
                })
                .min_size(rect.size())
                .align(Align2::LEFT_CENTER)
                .text_color(palette.text),
        )
        .changed();
    let clear_rect = Rect::from_center_size(
        Pos2::new(rect.right() - SPACE_12, rect.center().y),
        Vec2::splat(SPACE_12),
    );
    let clear = ui.interact(
        clear_rect,
        egui::Id::unique(("filter_clear", rect.min.x as i32, rect.min.y as i32)),
        Sense::click(),
    );
    if clear.hovered() {
        ui.painter()
            .rect_filled(clear_rect, CornerRadius::same(4), palette.selected);
    }
    draw_material_icon(ui.painter(), clear_rect, icons::ICON_CLOSE, palette.muted);
    if clear.clicked() && !query.is_empty() {
        query.clear();
        changed = true;
    }
    changed
}

/// The category footer shared by the page-icon picker and the reaction menu.
pub(super) fn category_bar(
    ui: &mut egui::Ui,
    active: EmojiCategory,
    palette: &Palette,
    include_custom: bool,
) -> Option<EmojiCategory> {
    let mut picked = None;
    ui.add_space(SPACE_6);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_4;
        for category in EmojiCategory::all()
            .iter()
            .filter(|category| include_custom || **category != EmojiCategory::Custom)
        {
            let selected = *category == active;
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(SPACE_24), Sense::click());
            if selected {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(5), palette.selected);
            } else if response.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(5), palette.hover);
            }
            draw_material_icon(
                ui.painter(),
                rect,
                category.icon(),
                if selected {
                    palette.accent
                } else {
                    palette.muted
                },
            );
            if response.on_hover_text(category.label()).clicked() {
                picked = Some(*category);
                ui.ctx().data_mut(|data| {
                    data.insert_temp(egui::Id::unique("emoji_category_scroll"), Some(*category));
                });
            }
        }
    });
    picked
}

/// One complete emoji picker: filter, categorized grid and category footer.
pub(super) struct EmojiPickerOutput {
    pub picked: Option<String>,
    pub category: EmojiCategory,
    pub custom: bool,
    pub query_changed: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn picker_content(
    ui: &mut egui::Ui,
    query: &mut String,
    selected: Option<&str>,
    recent: &[String],
    assets: &[ImageAsset],
    active: EmojiCategory,
    max_height: f32,
    palette: &Palette,
    include_custom: bool,
) -> EmojiPickerOutput {
    let query_changed = filter_field(ui, query, "Filter emoji…", ui.available_width(), palette);
    ui.add_space(SPACE_6);
    let (picked, visible, custom) = emoji_grid_sections(
        ui,
        query,
        selected,
        recent,
        assets,
        palette,
        max_height,
        include_custom,
    );
    let mut category = visible.unwrap_or(active);
    if let Some(clicked) = category_bar(ui, category, palette, include_custom) {
        category = clicked;
    }
    EmojiPickerOutput {
        picked,
        category,
        custom,
        query_changed,
    }
}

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

enum SectionRow {
    Header(EmojiCategory),
    Cells(Vec<usize>),
    CustomAssets(Vec<usize>),
    CustomAdd,
}

/// Sectioned emoji grid with category headers, search, recent entries and a
/// Custom footer. Returns the picked glyph, the category currently under the
/// viewport and whether the Custom add tile was clicked (spec-168).
#[allow(clippy::too_many_arguments)]
pub(super) fn emoji_grid_sections(
    ui: &mut egui::Ui,
    query: &str,
    selected: Option<&str>,
    recent: &[String],
    assets: &[ImageAsset],
    palette: &Palette,
    max_height: f32,
    include_custom: bool,
) -> (Option<String>, Option<EmojiCategory>, bool) {
    let entries = grid_entries(ui.ctx());
    let normalized = query.trim().to_lowercase();
    let matches = |index: usize| {
        let entry = &entries[index];
        catalog_matches_normalized(
            &localized_name_parts(&entry.glyph, &entry.name),
            &entry.keywords,
            &normalized,
        )
    };
    let mut rows: Vec<(EmojiCategory, SectionRow)> = Vec::new();
    for category in EmojiCategory::all() {
        if *category == EmojiCategory::Custom {
            if include_custom && normalized.is_empty() {
                rows.push((*category, SectionRow::Header(*category)));
                let custom: Vec<usize> = assets
                    .iter()
                    .enumerate()
                    .filter(|(_, asset)| asset.kind == crate::model::ImageAssetKind::CustomEmoji)
                    .map(|(index, _)| index)
                    .collect();
                for chunk in custom.chunks(ICON_PICKER_COLUMNS) {
                    rows.push((*category, SectionRow::CustomAssets(chunk.to_vec())));
                }
                rows.push((*category, SectionRow::CustomAdd));
            }
            continue;
        }
        let indices: Vec<usize> = if *category == EmojiCategory::Recent {
            recent
                .iter()
                .filter_map(|glyph| entries.iter().position(|entry| entry.glyph == *glyph))
                .filter(|index| matches(*index))
                .collect()
        } else {
            entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| {
                    category_for_parts(&entry.glyph, &entry.name, &entry.keywords) == *category
                })
                .map(|(index, _)| index)
                .filter(|index| matches(*index))
                .collect()
        };
        if indices.is_empty() {
            continue;
        }
        rows.push((*category, SectionRow::Header(*category)));
        for chunk in indices.chunks(ICON_PICKER_COLUMNS) {
            rows.push((*category, SectionRow::Cells(chunk.to_vec())));
        }
    }

    let scroll_id = egui::Id::unique("emoji_category_scroll");
    let scroll_to = ui
        .ctx()
        .data(|data| data.get_temp::<Option<EmojiCategory>>(scroll_id))
        .flatten();
    let offset = scroll_to.and_then(|category| {
        rows.iter()
            .position(|(row_category, row)| {
                *row_category == category && matches!(row, SectionRow::Header(_))
            })
            .map(|row| row as f32 * ICON_PICKER_ROW_HEIGHT)
    });
    if scroll_to.is_some() {
        ui.ctx()
            .data_mut(|data| data.insert_temp(scroll_id, None::<EmojiCategory>));
    }

    let mut picked = None;
    let mut custom_add = false;
    let mut area = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(max_height);
    if let Some(offset) = offset {
        area = area.vertical_scroll_offset(offset);
    }
    let output = area.show_rows(ui, ICON_PICKER_ROW_HEIGHT, rows.len(), |ui, range| {
        for row_index in range {
            match &rows[row_index].1 {
                SectionRow::Header(category) => {
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), ICON_PICKER_ROW_HEIGHT),
                        Sense::hover(),
                    );
                    ui.painter().text(
                        rect.min + Vec2::new(0.0, rect.height() / 2.0),
                        Align2::LEFT_CENTER,
                        category.label(),
                        FontId::proportional(FONT_CAPTION),
                        palette.muted,
                    );
                }
                SectionRow::Cells(indices) => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(PICKER_CELL_GAP);
                        for &index in indices {
                            let entry = &entries[index];
                            let is_selected = selected == Some(entry.glyph.as_str());
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(PICKER_CELL_WIDTH, PICKER_CELL_HEIGHT),
                                Sense::click(),
                            );
                            if is_selected {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(5),
                                    palette.selected,
                                );
                            } else if response.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(5),
                                    palette.hover,
                                );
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
                            response.on_hover_text(localized_name_parts(&entry.glyph, &entry.name));
                        }
                    });
                }
                SectionRow::CustomAssets(indices) => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(PICKER_CELL_GAP);
                        for &index in indices {
                            let asset = &assets[index];
                            let value = format!("asset:{}", asset.id);
                            let is_selected = selected == Some(value.as_str());
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(PICKER_CELL_WIDTH, PICKER_CELL_HEIGHT),
                                Sense::click(),
                            );
                            if is_selected {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(5),
                                    palette.selected,
                                );
                            } else if response.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(5),
                                    palette.hover,
                                );
                            }
                            super::image_asset::paint(ui.painter(), rect.shrink(2.0), asset);
                            if response.clicked() {
                                picked = Some(value);
                            }
                            response.on_hover_text(&asset.name);
                        }
                    });
                }
                SectionRow::CustomAdd => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(PICKER_CELL_GAP);
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(PICKER_CELL_WIDTH, PICKER_CELL_HEIGHT),
                            Sense::click(),
                        );
                        if response.hovered() {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(5), palette.hover);
                        }
                        super::icons::draw_material_icon(
                            ui.painter(),
                            rect,
                            egui_material_icons::icons::ICON_ADD,
                            palette.muted,
                        );
                        if response.clicked() {
                            custom_add = true;
                        }
                    });
                }
            }
        }
    });
    let first_visible = (output.state.clamped_offset().y / ICON_PICKER_ROW_HEIGHT).floor() as usize;
    let active = rows.get(first_visible).map(|(category, _)| *category);
    (picked, active, custom_add)
}
