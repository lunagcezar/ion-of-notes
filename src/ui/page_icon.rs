//! Page-icon customization: the glyph catalog and its floating picker (SRP).
//!
//! Clicking the large book icon opens a Notion-style picker with
//! Emoji / Icons / Upload tabs, a filter field, a Remove action and a grid of
//! glyphs. The chosen icon is stored on the `Page` and rendered everywhere by
//! `icons::draw_page_icon` (header, sidebar, breadcrumbs and tab strip), so the
//! customization is replicated rather than duplicated.
//!
//! The Emoji tab searches a named emoji catalog and the Icons tab shows the
//! curated Material Symbols catalog from `ui::icon_catalog` (spec-164).

use crate::i18n;
use crate::ui::constants as metrics;
use egui::{Color32, CornerRadius, FontId, Margin, Pos2, Sense, Stroke, Vec2};

use super::app::{Command, IconTab, ViewState};
use super::emoji_categories::EmojiCategory;
use super::icon_catalog::{EMOJI, ICONS, IconGlyph, catalog_matches_normalized, warmup_batch};
use super::icons::draw_material_icon;
use super::palette::Palette;
use std::sync::Arc;

/// Filtered catalog indices cached per tab and query. The grid only paints the
/// visible rows, so a large catalog no longer costs one widget per entry on
/// every frame (spec-060). The query is normalized once per scan (spec-102).
fn cached_indices(ctx: &egui::Context, tab: IconTab, query: &str) -> Arc<Vec<usize>> {
    let id = egui::Id::unique(("icon_picker_indices", tab, query));
    if let Some(cached) = ctx.data(|data| data.get_temp::<Arc<Vec<usize>>>(id)) {
        return cached;
    }
    let normalized = query.trim().to_lowercase();
    let indices: Vec<usize> = match tab {
        IconTab::Emoji => EMOJI
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                catalog_matches_normalized(entry.name, entry.keywords, &normalized)
            })
            .map(|(index, _)| index)
            .collect(),
        IconTab::Icons => ICONS
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                catalog_matches_normalized(entry.name, entry.keywords, &normalized)
            })
            .map(|(index, _)| index)
            .collect(),
        IconTab::Upload => Vec::new(),
    };
    let cached = Arc::new(indices);
    ctx.data_mut(|data| data.insert_temp(id, Arc::clone(&cached)));
    cached
}

/// Warm the emoji font atlas in small batches while the picker stays open.
///
/// The grid is already virtualized, but the first pass over a new row still
/// rasterizes each emoji into the font atlas. Pre-laying a batch per frame
/// keeps that work ahead of the scroll instead of hitching on every new row
/// (spec-156).
fn warm_emoji_glyphs(ctx: &egui::Context, budget: usize) {
    let id = egui::Id::unique("icon_picker_emoji_warmup");
    let cursor = ctx.data(|data| data.get_temp::<usize>(id)).unwrap_or(0);
    let Some(range) = warmup_batch(cursor, EMOJI.len(), budget) else {
        return;
    };
    ctx.fonts_mut(|fonts| {
        for entry in &EMOJI[range.clone()] {
            let _ = fonts.layout_no_wrap(
                entry.glyph.to_string(),
                FontId::proportional(metrics::PICKER_EMOJI_SIZE),
                Color32::BLACK,
            );
        }
    });
    ctx.data_mut(|data| data.insert_temp(id, range.end));
    if range.end < EMOJI.len() {
        ctx.request_repaint();
    }
}

/// Continue warming the emoji atlas while the app is idle (spec-156).
pub(super) fn warm_emoji_background(ctx: &egui::Context) {
    warm_emoji_glyphs(ctx, 64);
}

/// One selectable monochrome icon in the grid.
fn icon_button(
    ui: &mut egui::Ui,
    entry: &IconGlyph,
    selected: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(metrics::PICKER_CELL_WIDTH, metrics::PICKER_CELL_HEIGHT),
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
        rect.shrink(metrics::PICKER_ICON_INSET),
        entry.icon,
        color,
    );
    if response.clicked() {
        commands.push(Command::SetPageIcon(format!("icon:{}", entry.name)));
    }
    response.on_hover_text(entry.name);
}

fn render_emoji_category_bar(
    ui: &mut egui::Ui,
    active: EmojiCategory,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    ui.add_space(metrics::SPACE_6);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = metrics::SPACE_4;
        for category in EmojiCategory::all() {
            let selected = *category == active;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::splat(metrics::SPACE_24), Sense::click());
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
                commands.push(Command::SetIconCategory(*category));
                ui.ctx().data_mut(|data| {
                    data.insert_temp(egui::Id::unique("emoji_category_scroll"), Some(*category));
                });
            }
        }
    });
}

/// The floating icon picker, anchored next to the page icon.
pub(super) fn render_icon_picker(
    ctx: &egui::Context,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    if view.icon_picker_tab == IconTab::Emoji {
        warm_emoji_glyphs(ctx, 48);
    }
    let screen = ctx.viewport_rect();
    let size = Vec2::new(metrics::PICKER_DIALOG_WIDTH, metrics::PICKER_DIALOG_HEIGHT);
    let pos = Pos2::new(
        screen.left() + metrics::PICKER_DIALOG_LEFT,
        screen.top() + metrics::PICKER_DIALOG_TOP,
    );
    let resp = egui::Window::new("page_icon_picker")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(size)
        .fixed_pos(pos)
        .frame(
            egui::Frame::NONE
                .fill(palette.content)
                .corner_radius(CornerRadius::same(metrics::DIALOG_RADIUS))
                .inner_margin(Margin::same(metrics::PICKER_DIALOG_PADDING as i8))
                .stroke(Stroke::new(metrics::STROKE_HAIRLINE, palette.border)),
        )
        .show(ctx, |ui| {
            // Tabs + Remove. The active tab uses the normal selected
            // background; there is no separate underline (spec-057).
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (tab, label) in [
                    (IconTab::Emoji, "Emoji"),
                    (IconTab::Icons, "Icons"),
                    (IconTab::Upload, "Upload"),
                ] {
                    let active = view.icon_picker_tab == tab;
                    let text = egui::RichText::new(label)
                        .size(metrics::FONT_ROW)
                        .color(if active { palette.text } else { palette.muted });
                    if ui
                        .add(
                            egui::Button::new(text)
                                .frame(false)
                                .fill(if active {
                                    palette.selected
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CornerRadius::same(metrics::PICKER_TAB_RADIUS))
                                .min_size(Vec2::new(
                                    metrics::PICKER_TAB_MIN_WIDTH,
                                    metrics::PICKER_TAB_MIN_HEIGHT,
                                )),
                        )
                        .clicked()
                    {
                        commands.push(Command::SetIconTab(tab));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Remove")
                                    .size(metrics::FONT_CAPTION)
                                    .color(palette.muted),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        commands.push(Command::SetPageIcon(String::new()));
                    }
                });
            });
            ui.add_space(metrics::SPACE_12);

            // Filter field + shuffle (not meaningful for Upload).
            if view.icon_picker_tab != IconTab::Upload {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(
                            ui.available_width() - metrics::PICKER_FILTER_WIDTH_RESERVE,
                            metrics::PICKER_FILTER_HEIGHT,
                        ),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(metrics::ROW_RADIUS),
                        palette.hover,
                    );
                    let mut query = view.icon_picker_query.clone();
                    let hint = if view.icon_picker_tab == IconTab::Emoji {
                        "Filter emoji…"
                    } else {
                        "Filter icons…"
                    };
                    let field = ui.put(
                        rect,
                        egui::TextEdit::singleline(&mut query)
                            .frame(egui::Frame::NONE)
                            .font(FontId::proportional(metrics::FONT_ROW))
                            .hint_text(hint)
                            .margin(Margin::symmetric(metrics::SPACE_8 as i8, 0))
                            .min_size(rect.size())
                            .align(egui::Align2::LEFT_CENTER)
                            .text_color(palette.text),
                    );
                    if field.changed() {
                        commands.push(Command::SetIconQuery(query));
                    }
                    if ui
                        .add_sized(
                            Vec2::splat(metrics::PICKER_SHUFFLE_SIZE),
                            egui::Button::new(
                                egui::RichText::new("⤨")
                                    .size(metrics::PICKER_SHUFFLE_GLYPH)
                                    .color(palette.muted),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        let indices =
                            cached_indices(ui.ctx(), view.icon_picker_tab, &view.icon_picker_query);
                        let pick_index = indices
                            .get((view.icon_picker_query.len() + 3) % indices.len().max(1))
                            .copied();
                        let pick = match view.icon_picker_tab {
                            IconTab::Emoji => pick_index
                                .and_then(|index| EMOJI.get(index))
                                .map(|entry| entry.glyph.to_string()),
                            IconTab::Icons => pick_index
                                .and_then(|index| ICONS.get(index))
                                .map(|entry| format!("icon:{}", entry.name)),
                            IconTab::Upload => None,
                        };
                        if let Some(icon) = pick {
                            commands.push(Command::SetPageIcon(icon));
                        }
                    }
                });
            }
            ui.add_space(metrics::SPACE_10);

            match view.icon_picker_tab {
                IconTab::Upload => {
                    ui.add_space(metrics::SPACE_6);
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(i18n::t("upload_an_image"))
                                    .size(metrics::FONT_ROW),
                            )
                            .min_size(Vec2::new(360.0, metrics::SPACE_36)),
                        )
                        .clicked()
                    {
                        commands.push(Command::PickPageIconFile);
                    }
                    ui.add_space(metrics::SPACE_6);
                    let mut source = view.upload_source.clone();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut source)
                                .desired_width(f32::INFINITY)
                                .hint_text(i18n::t("image_url_or_path"))
                                .text_color(palette.text),
                        )
                        .changed()
                    {
                        commands.push(Command::SetUploadSource(source));
                    }
                    ui.add_space(metrics::SPACE_6);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(i18n::t("paste_from_clipboard"))
                                        .size(metrics::FONT_CAPTION)
                                        .color(palette.muted),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            commands.push(Command::PastePageIcon);
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(i18n::t("use_image"))
                                        .size(metrics::FONT_CAPTION)
                                        .color(Color32::WHITE),
                                )
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(metrics::ROW_RADIUS)),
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
                                .size(metrics::FONT_MICRO)
                                .color(palette.muted),
                        );
                    }
                }
                IconTab::Emoji => {
                    let query = view.icon_picker_query.trim();
                    let (picked, active, custom) = super::emoji_picker::emoji_grid_sections(
                        ui,
                        query,
                        Some(view.page_icon.as_str()),
                        &view.icon_recent,
                        &view.assets,
                        palette,
                        (ui.available_height() - metrics::SPACE_36).max(120.0),
                    );
                    if let Some(glyph) = picked {
                        commands.push(Command::PushRecentEmoji(glyph.clone()));
                        commands.push(Command::SetPageIcon(glyph));
                    } else if !query.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("No emoji match “{query}”"))
                                .size(metrics::FONT_CAPTION)
                                .color(palette.muted),
                        );
                    }
                    if let Some(active) = active
                        && active != view.icon_category
                    {
                        commands.push(Command::SetIconCategory(active));
                    }
                    if custom {
                        commands.push(Command::OpenCustomEmoji);
                    }
                    render_emoji_category_bar(ui, view.icon_category, palette, commands);
                }
                IconTab::Icons => {
                    let query = view.icon_picker_query.trim();
                    let indices = cached_indices(ctx, view.icon_picker_tab, query);
                    if indices.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("No icons match “{query}”"))
                                .size(metrics::FONT_CAPTION)
                                .color(palette.muted),
                        );
                    } else {
                        let rows = indices.len().div_ceil(metrics::ICON_PICKER_COLUMNS);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show_rows(ui, metrics::ICON_PICKER_ROW_HEIGHT, rows, |ui, range| {
                                for row in range {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing =
                                            Vec2::splat(metrics::PICKER_CELL_GAP);
                                        for column in 0..metrics::ICON_PICKER_COLUMNS {
                                            let slot = row * metrics::ICON_PICKER_COLUMNS + column;
                                            let Some(&index) = indices.get(slot) else {
                                                break;
                                            };
                                            let entry = &ICONS[index];
                                            let selected = view.page_icon.strip_prefix("icon:")
                                                == Some(entry.name);
                                            icon_button(ui, entry, selected, palette, commands);
                                        }
                                    });
                                }
                            });
                    }
                }
            }
        });
    if !view.custom_emoji_open
        && let Some(inner) = resp
        && ctx.input(|i| i.pointer.any_click())
        && ctx.input(|i| {
            i.pointer
                .interact_pos()
                .is_some_and(|p| !inner.response.rect.contains(p))
        })
    {
        commands.push(Command::CloseIconPicker);
    }
    if view.custom_emoji_open {
        render_custom_emoji_dialog(ctx, view, palette, commands);
    }
}

fn render_custom_emoji_dialog(
    ctx: &egui::Context,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    egui::Window::new(i18n::t("add_custom_emoji"))
        .id(egui::Id::unique("add_custom_emoji"))
        .anchor(egui::Align2::LEFT_TOP, Vec2::new(430.0, 250.0))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(i18n::t("custom_emoji_description"))
                    .size(metrics::FONT_CAPTION)
                    .color(palette.muted),
            );
            ui.add_space(metrics::SPACE_10);
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(i18n::t("upload_an_image")).size(metrics::FONT_ROW),
                    )
                    .min_size(Vec2::new(360.0, metrics::SPACE_36)),
                )
                .clicked()
            {
                commands.push(Command::PickCustomEmojiFile);
            }
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new(i18n::t("paste_from_clipboard"))
                            .size(metrics::FONT_CAPTION)
                            .color(palette.muted),
                    )
                    .frame(false),
                )
                .clicked()
            {
                commands.push(Command::PasteCustomEmoji);
            }
            if !view.custom_emoji_source.is_empty() {
                ui.label(
                    egui::RichText::new(&view.custom_emoji_source)
                        .size(metrics::FONT_MICRO)
                        .color(palette.muted),
                );
            }
            if let Some(status) = &view.custom_emoji_status {
                ui.label(
                    egui::RichText::new(status)
                        .size(metrics::FONT_MICRO)
                        .color(palette.muted),
                );
            }
            ui.add_space(metrics::SPACE_8);
            ui.label(
                egui::RichText::new(i18n::t("emoji_name"))
                    .size(metrics::FONT_CAPTION)
                    .color(palette.muted),
            );
            let mut name = view.custom_emoji_name.clone();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut name)
                        .desired_width(360.0)
                        .hint_text("have-fun-with-it"),
                )
                .changed()
            {
                commands.push(Command::SetCustomEmojiName(name));
            }
            ui.add_space(metrics::SPACE_8);
            ui.horizontal(|ui| {
                if ui.button(i18n::t("cancel")).clicked() {
                    commands.push(Command::CloseCustomEmoji);
                }
                if ui.button(i18n::t("save")).clicked() {
                    commands.push(Command::SaveCustomEmoji);
                }
            });
        });
}
