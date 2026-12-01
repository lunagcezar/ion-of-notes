//! Icons and Upload tab content for the page-icon picker.
//!
//! The dialog shell lives in `page_icon`; these functions are the reusable
//! tab components (spec-180).

use egui::{Color32, CornerRadius, Sense, Vec2};

use super::commands::Command;
use super::constants::{
    FONT_CAPTION, FONT_MICRO, FONT_ROW, ICON_PICKER_COLUMNS, ICON_PICKER_ROW_HEIGHT,
    PICKER_CELL_GAP, PICKER_CELL_HEIGHT, PICKER_CELL_WIDTH, PICKER_ICON_INSET, ROW_RADIUS, SPACE_8,
    SPACE_30,
};
use super::icon_catalog::{ICONS, catalog_matches_normalized};
use super::palette::Palette;
use super::view::ViewState;
use crate::i18n;

/// The icons tab. Returns `icon:<name>` when a tile is picked.
pub(super) fn icon_grid(
    ui: &mut egui::Ui,
    query: &str,
    selected_icon: &str,
    palette: &Palette,
    max_height: f32,
) -> Option<String> {
    let normalized = query.trim().to_lowercase();
    let indices: Vec<usize> = ICONS
        .iter()
        .enumerate()
        .filter(|(_, entry)| catalog_matches_normalized(entry.name, entry.keywords, &normalized))
        .map(|(index, _)| index)
        .collect();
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
                        let entry = &ICONS[index];
                        let selected = selected_icon.strip_prefix("icon:") == Some(entry.name);
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(PICKER_CELL_WIDTH, PICKER_CELL_HEIGHT),
                            Sense::click(),
                        );
                        if selected {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(5), palette.selected);
                        } else if response.hovered() {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(5), palette.hover);
                        }
                        let color = if response.hovered() || selected {
                            palette.text
                        } else {
                            palette.muted
                        };
                        super::icons::draw_material_icon(
                            ui.painter(),
                            rect.shrink(PICKER_ICON_INSET),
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

/// The upload tab, shared by the page-icon dialog.
pub(super) fn upload_tab(
    ui: &mut egui::Ui,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let mut source = view.upload_source.clone();
    if super::emoji_picker::filter_field(
        ui,
        &mut source,
        &i18n::t("image_url_or_path"),
        ui.available_width(),
        palette,
    ) {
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
        if ui
            .add_sized(
                Vec2::new(ui.available_width().min(120.0), SPACE_30),
                egui::Button::new(
                    egui::RichText::new(i18n::t("use_image"))
                        .size(FONT_CAPTION)
                        .color(Color32::WHITE),
                )
                .fill(palette.accent)
                .corner_radius(CornerRadius::same(ROW_RADIUS)),
            )
            .clicked()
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
