//! Icons and Upload tab content for the page-icon picker.
//!
//! The dialog shell lives in `page_icon`; these functions are the reusable
//! tab components (spec-180).

use egui::Vec2;

use super::commands::Command;
use super::constants::{
    FONT_CAPTION, FONT_MICRO, FONT_ROW, ICON_PICKER_COLUMNS, ICON_PICKER_ROW_HEIGHT,
    PICKER_CELL_GAP, PICKER_ICON_INSET, SPACE_8, SPACE_30,
};
use super::icon_catalog::{ICONS, catalog_matches_normalized};
use super::palette::Palette;
use super::view::ViewState;
use super::widgets::primary_button;
use crate::i18n;

/// The icons tab. Returns `icon:<name>` when a tile is picked.
pub(super) fn icon_grid(
    ui: &mut egui::Ui,
    query: &str,
    selected_icon: &str,
    palette: &Palette,
    max_height: f32,
) -> Option<String> {
    let indices = cached_icon_indices(ui.ctx(), query);
    if indices.is_empty() {
        ui.label(
            egui::RichText::new(format!("No icons match “{}”", query.trim()))
                .size(FONT_CAPTION)
                .color(palette.muted),
        );
        return None;
    }
    let rows = indices.len().div_ceil(ICON_PICKER_COLUMNS);
    let mut picked = None;
    crate::ui::autoscroll::ScrollArea::vertical()
        .auto_shrink([false, true])
        .max_height(max_height)
        .show_rows(ui, ICON_PICKER_ROW_HEIGHT, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(PICKER_CELL_GAP);
                    let cell = super::widgets::picker_cell_width(ui);
                    for column in 0..ICON_PICKER_COLUMNS {
                        let slot = row * ICON_PICKER_COLUMNS + column;
                        let Some(&index) = indices.get(slot) else {
                            break;
                        };
                        let entry = &ICONS[index];
                        let selected = selected_icon.strip_prefix("icon:") == Some(entry.name);
                        let (rect, response) =
                            super::widgets::picker_cell(ui, selected, cell, palette);
                        let color = if response.hovered() || selected {
                            palette.text
                        } else {
                            palette.muted
                        };
                        super::icons::draw_material_icon(
                            ui.painter(),
                            egui::Rect::from_center_size(
                                rect.center(),
                                Vec2::new(
                                    rect.width().min(super::constants::PICKER_CELL_WIDTH),
                                    rect.height(),
                                ),
                            )
                            .shrink(PICKER_ICON_INSET),
                            entry.icon,
                            color,
                        );
                        if response.clicked() {
                            picked = Some(format!("icon:{}", entry.name));
                        }
                        response.on_hover_text(entry.name);
                    }
                });
            }
        });
    picked
}

/// Filtered icon indices, cached until the normalized query or locale changes.
fn cached_icon_indices(ctx: &egui::Context, query: &str) -> std::sync::Arc<Vec<usize>> {
    use std::hash::{Hash, Hasher};
    let normalized = query.trim().to_lowercase();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    normalized.hash(&mut hasher);
    crate::i18n::current_locale().hash(&mut hasher);
    let key = hasher.finish();
    let id = egui::Id::unique("icon_grid_indices");
    if let Some((cached_key, indices)) =
        ctx.data(|data| data.get_temp::<(u64, std::sync::Arc<Vec<usize>>)>(id))
        && cached_key == key
    {
        return indices;
    }
    let indices = std::sync::Arc::new(
        ICONS
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                catalog_matches_normalized(entry.name, entry.keywords, &normalized)
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>(),
    );
    ctx.data_mut(|data| data.insert_temp(id, (key, std::sync::Arc::clone(&indices))));
    indices
}

/// The upload tab, shared by the page-icon dialog.
pub(super) fn upload_tab(
    ui: &mut egui::Ui,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let mut source = view.upload_source.clone();
    if super::widgets::input_field(
        ui,
        &mut source,
        &i18n::t("image_url_or_path"),
        ui.available_width(),
        false,
        usize::MAX,
        palette,
    )
    .changed()
    {
        commands.push(Command::SetUploadSource(source));
    }
    ui.add_space(SPACE_8);
    if ui
        .add_sized(
            Vec2::new(ui.available_width(), SPACE_30),
            egui::Button::new(egui::RichText::new(i18n::t("upload_an_image")).size(FONT_ROW)),
        )
        .clicked()
    {
        commands.push(Command::PickPageIconFile);
    }
    ui.add_space(SPACE_8);
    ui.horizontal(|ui| {
        if ui
            .add(
                egui::Button::new(
                    egui::RichText::new(i18n::t("paste_from_clipboard"))
                        .size(FONT_CAPTION)
                        .color(palette.muted),
                )
                .frame(false),
            )
            .clicked()
        {
            commands.push(Command::PastePageIcon);
        }
        let size = Vec2::new(ui.available_width().min(120.0), SPACE_30);
        if primary_button(ui, &i18n::t("use_image"), size, palette).clicked()
            && !view.upload_source.trim().is_empty()
        {
            commands.push(Command::UploadPageIcon);
        }
    });
    if let Some(status) = &view.upload_status {
        ui.label(
            egui::RichText::new(status)
                .size(FONT_MICRO)
                .color(palette.muted),
        );
    }
}
