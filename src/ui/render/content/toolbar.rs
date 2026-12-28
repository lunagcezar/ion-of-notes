//! Floating toolbar for text and page-level block selections (specs 157-158).
//!
//! It renders beside the selection, offers rich inline/block formatting and
//! opens one compact panel at a time. Every click becomes a `Command`; nothing
//! is mutated here.

use crate::model::{Block, BlockKind};
use egui::{Align2, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Stroke, Vec2};
use std::ops::Range;

use crate::ui::constants::{
    BLOCK_TYPE_MENU_MAX_HEIGHT, BLOCK_TYPE_MENU_WIDTH, FONT_CAPTION, FONT_MICRO, FONT_ROW,
    MENU_HINT_SIZE, MENU_ROW_HEIGHT, MENU_ROW_RADIUS, MENU_TEXT_SIZE, POPOVER_RADIUS,
    SELECTION_BUTTON_SIZE, SELECTION_TOOLBAR_GAP, SELECTION_TOOLBAR_HEIGHT, SELECTION_TYPE_WIDTH,
    SPACE_2, SPACE_4, SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_16, SPACE_24, SPACE_28, SPACE_36,
    STROKE_EMPHASIS, STROKE_HAIRLINE, TOOLBAR_COLOR_PANEL_HEIGHT, TOOLBAR_COLOR_PANEL_WIDTH,
    TOOLBAR_COMMENT_PANEL_HEIGHT, TOOLBAR_COMMENT_PANEL_WIDTH, TOOLBAR_LINK_PANEL_HEIGHT,
    TOOLBAR_LINK_PANEL_WIDTH, TOOLBAR_MORE_PANEL_HEIGHT, TOOLBAR_MORE_PANEL_WIDTH,
    TOOLBAR_REACT_GRID_HEIGHT, TOOLBAR_REACT_PANEL_HEIGHT, TOOLBAR_REACT_PANEL_WIDTH,
};

use super::super::super::block_selection::{
    BlockFormat, selected_block_ranges, text_color as range_color, text_has_format, text_has_link,
    text_is_equation, turn_into_kinds,
};
use super::super::super::commands::{BlockToolbarPanel, Command};
use super::super::super::emoji_categories::EmojiCategory;
use super::super::super::emoji_picker::picker_content;
use super::super::super::icons::{
    draw_check, draw_chevron, draw_ellipsis, draw_emoji, draw_link, draw_note, draw_page_icon,
    draw_person, icon_button, page_icon_letter, send_button,
};
use super::super::super::palette::{Palette, TEXT_COLOR_NAMES, text_color as palette_text_color};
use super::super::super::widgets::primary_button_auto;
use super::ContentView;
use super::blocks::TextSelection;

/// A page title/icon pair shown as a recent link target.
pub(super) type RecentPage = (String, String, String);

/// Prefer the right gutter and keep the toolbar clear of text above the selection.
pub fn block_toolbar_position(
    selection: Rect,
    document_right: f32,
    viewport: Rect,
    toolbar: Vec2,
) -> Pos2 {
    let gap = SELECTION_TOOLBAR_GAP;
    let left = viewport.left() + gap;
    let top = viewport.top() + gap;
    let right = (viewport.right() - toolbar.x - gap).max(left);
    let bottom = (viewport.bottom() - toolbar.y - gap).max(top);
    let beside = document_right + gap;
    if beside >= left && beside <= right {
        return Pos2::new(beside, selection.top().clamp(top, bottom));
    }
    let above = selection.top() - toolbar.y - gap;
    let below = selection.bottom() + gap;
    let y = if below >= top && below <= bottom {
        below
    } else if above >= top && above <= bottom {
        above
    } else {
        bottom
    };
    Pos2::new((document_right - toolbar.x).clamp(left, right), y)
}

enum Target<'a> {
    Blocks(Vec<(&'a Block, Range<usize>)>),
    Text(&'a Block, TextSelection),
}

impl Target<'_> {
    fn type_label(&self, common: Option<BlockKind>) -> &'static str {
        common.map_or("Mixed", |kind| kind.label())
    }

    fn color(&self) -> String {
        match self {
            Target::Text(block, text) => {
                range_color(block, text.start, text.end).unwrap_or_else(|| "default".to_string())
            }
            Target::Blocks(blocks) => {
                let (block, range) = &blocks[0];
                range_color(block, range.start, range.end).unwrap_or_else(|| "default".to_string())
            }
        }
    }

    fn has_link(&self) -> bool {
        match self {
            Target::Text(block, text) => text_has_link(block, text.start, text.end),
            Target::Blocks(blocks) => blocks
                .iter()
                .all(|(block, range)| text_has_link(block, range.start, range.end)),
        }
    }
}

/// Paint the toolbar and, when enabled, its open panel.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_block_toolbar(
    ctx: &egui::Context,
    anchor: Rect,
    document_right: f32,
    viewport: Rect,
    blocks: &[Block],
    recent_pages: &[RecentPage],
    text_selection: Option<&TextSelection>,
    view: &ContentView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    let selected: Vec<_> = selected_block_ranges(
        blocks,
        &view.page_selection,
        view.block_text_selection.as_ref(),
    )
    .into_iter()
    .filter(|(_, range)| view.block_text_selection.is_none() || !range.is_empty())
    .map(|(index, range)| (&blocks[index], range))
    .collect();
    // A live text selection always wins over a page-level block selection, so
    // an inline style click can never fall back to "format the whole block".
    // The persisted inline selection is only a fallback when no block rows are
    // selected, which keeps Ctrl+A-again block actions working (spec-163).
    let text = if let Some(text) = text_selection.cloned() {
        Some(text)
    } else if selected.is_empty() {
        view.inline_selection
            .as_ref()
            .and_then(|(block, start, end)| {
                blocks
                    .iter()
                    .find(|candidate| &candidate.id == block)
                    .map(|_| TextSelection {
                        block: block.clone(),
                        start: *start,
                        end: *end,
                        rect: anchor,
                    })
            })
    } else {
        None
    };
    let target = if let Some(text) = text {
        let block = blocks.iter().find(|block| block.id == text.block)?;
        Target::Text(block, text)
    } else if !selected.is_empty() {
        Target::Blocks(selected)
    } else {
        return None;
    };

    let common = match &target {
        Target::Blocks(blocks) => {
            let first = blocks[0].0.kind;
            blocks
                .iter()
                .all(|(block, _)| block.kind == first)
                .then_some(first)
        }
        Target::Text(block, _) => Some(block.kind),
    };
    let formats = [
        BlockFormat::Bold,
        BlockFormat::Italic,
        BlockFormat::Underline,
        BlockFormat::Strikethrough,
        BlockFormat::Code,
    ];
    // Inline styles belong to the selected characters only. A page-level block
    // selection has no character range, so those buttons are not offered at
    // all; heading/list hierarchy is changed through the type menu instead
    // (spec-163).
    let active: Vec<bool> = match &target {
        Target::Text(block, text) => formats
            .iter()
            .map(|format| text_has_format(block, text.start, text.end, *format))
            .collect(),
        Target::Blocks(_) => Vec::new(),
    };

    let button = SELECTION_BUTTON_SIZE + SPACE_2;
    let block_width = SELECTION_TYPE_WIDTH + 5.0 * button + 2.0 * (SPACE_4 + STROKE_HAIRLINE);
    let (selection, width) = match &target {
        Target::Text(_, text) => {
            let inline_width = (formats.len() as f32 + 1.0) * button
                + 2.0 * (SPACE_12 + SPACE_2)
                + (SPACE_36 - SELECTION_BUTTON_SIZE);
            (text.rect, block_width + inline_width)
        }
        Target::Blocks(_) => (anchor, block_width),
    };
    let pos = block_toolbar_position(
        selection,
        document_right,
        viewport,
        Vec2::new(width, SELECTION_TOOLBAR_HEIGHT),
    );

    let area = egui::Area::new(egui::Id::unique("block_selection_toolbar"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(palette.content)
                .corner_radius(CornerRadius::same(POPOVER_RADIUS))
                .stroke(Stroke::new(STROKE_HAIRLINE, palette.border))
                .inner_margin(Margin::symmetric(SPACE_4 as i8, SPACE_4 as i8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(SPACE_2, 0.0);
                        let label = target.type_label(common);
                        if type_button(ui, label, palette).clicked() {
                            open_text_panel(&target, BlockToolbarPanel::Type, commands);
                        }
                        if color_button(ui, &target.color(), palette).clicked() {
                            open_text_panel(&target, BlockToolbarPanel::Color, commands);
                        }
                        if let Target::Text(block, text) = &target {
                            divider(ui, palette);
                            for (format, is_active) in formats.iter().zip(&active) {
                                if format_button(ui, *format, *is_active, palette)
                                    .on_hover_text(format.name())
                                    .clicked()
                                {
                                    commands.push(Command::ToggleBlockTextFormat {
                                        block: block.id.clone(),
                                        start: text.start,
                                        end: text.end,
                                        format: *format,
                                    });
                                }
                            }
                            divider(ui, palette);
                        }
                        if icon_button(ui, SELECTION_BUTTON_SIZE, palette, draw_link)
                            .on_hover_text(if target.has_link() {
                                "Edit link"
                            } else {
                                "Add link"
                            })
                            .clicked()
                        {
                            open_text_panel(&target, BlockToolbarPanel::Link, commands);
                        }
                        if icon_button(ui, SELECTION_BUTTON_SIZE, palette, draw_note)
                            .on_hover_text("Comment")
                            .clicked()
                        {
                            open_text_panel(&target, BlockToolbarPanel::Comment, commands);
                        }
                        if react_button(ui, palette).clicked() {
                            open_text_panel(&target, BlockToolbarPanel::React, commands);
                        }
                        if let Target::Text(block, text) = &target
                            && equation_button(
                                ui,
                                text_is_equation(block, text.start, text.end),
                                palette,
                            )
                            .on_hover_text("Mark as equation")
                            .clicked()
                        {
                            commands.push(Command::MarkBlockTextEquation {
                                block: block.id.clone(),
                                start: text.start,
                                end: text.end,
                            });
                        }
                        if icon_button(ui, SELECTION_BUTTON_SIZE, palette, draw_ellipsis)
                            .on_hover_text("More options")
                            .clicked()
                        {
                            open_text_panel(&target, BlockToolbarPanel::More, commands);
                        }
                    });
                });
        });
    let Some(panel) = view.block_toolbar_panel else {
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::unique("block_toolbar_hit"), area.response.rect);
        });
        return Some(area.response.rect);
    };
    let panel_rect = match panel {
        BlockToolbarPanel::Type => {
            render_type_menu(ctx, area.response.rect, common, &target, palette, commands)
        }
        BlockToolbarPanel::Color => {
            render_color_panel(ctx, area.response.rect, &target, palette, commands)
        }
        BlockToolbarPanel::Link => render_link_panel(
            ctx,
            area.response.rect,
            &target,
            recent_pages,
            view,
            palette,
            commands,
        ),
        BlockToolbarPanel::Comment => {
            render_comment_panel(ctx, area.response.rect, &target, view, palette, commands)
        }
        BlockToolbarPanel::React => {
            render_react_panel(ctx, area.response.rect, &target, palette, commands)
        }
        BlockToolbarPanel::More => render_more_panel(
            ctx,
            area.response.rect,
            &target,
            view.block_text_selection.is_some(),
            palette,
            commands,
        ),
    };

    let Some(panel_rect) = panel_rect else {
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::unique("block_toolbar_hit"), area.response.rect);
        });
        return Some(area.response.rect);
    };
    ctx.data_mut(|data| {
        data.insert_temp(
            egui::Id::unique("block_toolbar_hit"),
            area.response.rect.union(panel_rect),
        );
    });

    if ctx.input(|i| i.pointer.any_click())
        && let Some(pointer) = ctx.input(|i| i.pointer.interact_pos())
        && !area.response.rect.contains(pointer)
        && !panel_rect.contains(pointer)
    {
        commands.push(Command::CloseBlockToolbarPanel);
    }
    Some(area.response.rect.union(panel_rect))
}

fn open_text_panel(target: &Target<'_>, panel: BlockToolbarPanel, commands: &mut Vec<Command>) {
    match target {
        Target::Text(block, text) => {
            commands.push(Command::SetInlineSelection {
                block: block.id.clone(),
                start: text.start,
                end: text.end,
            });
        }
        Target::Blocks(blocks) => {
            let (block, range) = &blocks[0];
            commands.push(Command::SetInlineSelection {
                block: block.id.clone(),
                start: range.start,
                end: range.end,
            });
        }
    }
    commands.push(Command::ToggleBlockToolbarPanel(panel));
}

fn type_button(ui: &mut egui::Ui, label: &str, palette: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(SELECTION_TYPE_WIDTH, SELECTION_BUTTON_SIZE),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    let y = rect.center().y;
    ui.painter().text(
        Pos2::new(rect.left() + SPACE_8, y),
        Align2::LEFT_CENTER,
        "T",
        FontId::proportional(MENU_HINT_SIZE),
        palette.muted,
    );
    ui.painter().text(
        Pos2::new(rect.left() + SPACE_24, y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FONT_ROW),
        palette.text,
    );
    draw_chevron(
        ui.painter(),
        Rect::from_center_size(Pos2::new(rect.right() - SPACE_10, y), Vec2::splat(SPACE_8)),
        false,
        palette.muted,
    );
    response
}

fn color_button(ui: &mut egui::Ui, color: &str, palette: &Palette) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(SELECTION_BUTTON_SIZE), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    let swatch = palette_text_color(color, palette.dark);
    ui.painter().text(
        rect.center() - Vec2::new(0.0, SPACE_2),
        Align2::CENTER_CENTER,
        "A",
        FontId::proportional(FONT_ROW),
        palette.text,
    );
    ui.painter().hline(
        (rect.left() + SPACE_6)..=(rect.right() - SPACE_6),
        rect.bottom() - SPACE_4,
        Stroke::new(2.0, swatch),
    );
    response
}

fn react_button(ui: &mut egui::Ui, palette: &Palette) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(SELECTION_BUTTON_SIZE), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    draw_emoji(ui.painter(), rect, palette.text);
    response
}

fn equation_button(ui: &mut egui::Ui, active: bool, palette: &Palette) -> egui::Response {
    format_label_button(ui, "fx", active, palette)
}

fn format_label_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    palette: &Palette,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(SELECTION_BUTTON_SIZE), Sense::click());
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.selected);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(FONT_MICRO),
        if active { palette.accent } else { palette.text },
    );
    response
}

fn divider(ui: &mut egui::Ui, palette: &Palette) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(SPACE_12, SELECTION_BUTTON_SIZE), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.shrink(SPACE_6).y_range(),
        Stroke::new(STROKE_HAIRLINE, palette.border),
    );
}

fn format_button(
    ui: &mut egui::Ui,
    format: BlockFormat,
    active: bool,
    palette: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(
            if format == BlockFormat::Code {
                SPACE_36
            } else {
                SELECTION_BUTTON_SIZE
            },
            SELECTION_BUTTON_SIZE,
        ),
        Sense::click(),
    );
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.selected);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        format.label(),
        FontId::proportional(if format == BlockFormat::Code {
            FONT_MICRO
        } else {
            FONT_ROW
        }),
        if active { palette.accent } else { palette.text },
    );
    response
}

/// Shared floating panel frame. Returns the panel rect, or `None` when the
/// panel did not render.
fn panel_area(
    ctx: &egui::Context,
    panel: BlockToolbarPanel,
    toolbar: Rect,
    width: f32,
    height: f32,
    palette: &Palette,
    add: impl FnOnce(&mut egui::Ui),
) -> Option<Rect> {
    let id = egui::Id::unique(("block_toolbar_panel", panel));
    let height_id = id.with("content_height");
    let viewport = ctx.viewport_rect().shrink(SPACE_8);
    let frame = 2.0 * (SPACE_6 + STROKE_HAIRLINE);
    let gap = SPACE_6;
    let above = toolbar.top() - gap;
    let below = toolbar.bottom() + gap;
    let above_room = above - viewport.top();
    let below_room = viewport.bottom() - below;
    let measured = ctx.data(|data| data.get_temp::<f32>(height_id));
    let desired_height = measured.unwrap_or(height).min(height) + frame;
    let open_below =
        below_room >= desired_height || (above_room < desired_height && below_room >= above_room);
    let (pivot, y, room) = if open_below {
        (Align2::RIGHT_TOP, below, below_room)
    } else {
        (Align2::RIGHT_BOTTOM, above, above_room)
    };
    let inner_height = (room - frame).min(height).max(1.0);
    let width = width.min((viewport.width() - frame).max(1.0));
    let outer_width = width + frame;
    let x = toolbar
        .right()
        .max(viewport.left() + outer_width)
        .min(viewport.right());
    let response = egui::Area::new(id)
        .order(egui::Order::Tooltip)
        .constrain_to(viewport)
        .default_size(Vec2::new(outer_width, desired_height.min(room.max(1.0))))
        .pivot(pivot)
        .fixed_pos(Pos2::new(x, y))
        .show(ctx, |ui| {
            let content_height = egui::Frame::NONE
                .fill(palette.content)
                .corner_radius(CornerRadius::same(POPOVER_RADIUS))
                .stroke(Stroke::new(STROKE_HAIRLINE, palette.border))
                .inner_margin(Margin::same(SPACE_6 as i8))
                .show(ui, |ui| {
                    ui.set_width(width);
                    crate::ui::autoscroll::ScrollArea::vertical()
                        .auto_shrink([false, true])
                        .max_height(inner_height)
                        .show(ui, add)
                        .content_size
                        .y
                })
                .inner;
            ctx.data_mut(|data| data.insert_temp(height_id, content_height));
            if measured.is_none_or(|previous| (previous - content_height).abs() > 0.5) {
                ctx.request_repaint();
            }
        });
    Some(response.response.rect)
}

fn render_type_menu(
    ctx: &egui::Context,
    toolbar: Rect,
    common: Option<BlockKind>,
    target: &Target<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    panel_area(
        ctx,
        BlockToolbarPanel::Type,
        toolbar,
        BLOCK_TYPE_MENU_WIDTH,
        BLOCK_TYPE_MENU_MAX_HEIGHT,
        palette,
        |ui| {
            for kind in turn_into_kinds() {
                if type_row(ui, *kind, common == Some(*kind), palette).clicked() {
                    commands.push(match target {
                        Target::Blocks(_) => Command::SetSelectedBlocksKind(*kind),
                        Target::Text(block, _) => Command::SetBlockKind(block.id.clone(), *kind),
                    });
                    commands.push(Command::CloseBlockToolbarPanel);
                }
            }
        },
    )
}

fn type_row(ui: &mut egui::Ui, kind: BlockKind, active: bool, palette: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), MENU_ROW_HEIGHT),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    let y = rect.center().y;
    ui.painter().text(
        Pos2::new(rect.left() + SPACE_8, y),
        Align2::LEFT_CENTER,
        kind_glyph(kind),
        FontId::monospace(FONT_CAPTION),
        palette.muted,
    );
    ui.painter().text(
        Pos2::new(rect.left() + SPACE_36, y),
        Align2::LEFT_CENTER,
        kind.label(),
        FontId::proportional(MENU_TEXT_SIZE),
        palette.text,
    );
    if active {
        draw_check(
            ui.painter(),
            Rect::from_center_size(Pos2::new(rect.right() - SPACE_10, y), Vec2::splat(SPACE_10)),
            palette.accent,
        );
    }
    response
}

fn render_color_panel(
    ctx: &egui::Context,
    toolbar: Rect,
    target: &Target<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    let current = target.color();
    panel_area(
        ctx,
        BlockToolbarPanel::Color,
        toolbar,
        TOOLBAR_COLOR_PANEL_WIDTH,
        TOOLBAR_COLOR_PANEL_HEIGHT,
        palette,
        |ui| {
            ui.label(
                egui::RichText::new("Text color")
                    .size(FONT_CAPTION)
                    .color(palette.muted),
            );
            ui.add_space(SPACE_6);
            for chunk in TEXT_COLOR_NAMES.chunks(5) {
                ui.horizontal(|ui| {
                    for name in chunk {
                        let selected = current == *name;
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::splat(SELECTION_BUTTON_SIZE),
                            Sense::click(),
                        );
                        if response.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(MENU_ROW_RADIUS),
                                palette.hover,
                            );
                        }
                        ui.painter().circle_filled(
                            rect.center(),
                            SPACE_8,
                            palette_text_color(name, palette.dark),
                        );
                        if selected {
                            ui.painter().circle_stroke(
                                rect.center(),
                                SPACE_10,
                                Stroke::new(STROKE_EMPHASIS, palette.accent),
                            );
                        }
                        if response.clicked() {
                            match target {
                                Target::Blocks(_) => commands
                                    .push(Command::SetSelectedBlocksTextColor((*name).to_string())),
                                Target::Text(block, text) => {
                                    commands.push(Command::SetBlockTextColor {
                                        block: block.id.clone(),
                                        start: text.start,
                                        end: text.end,
                                        color: (*name).to_string(),
                                    });
                                }
                            }
                            commands.push(Command::CloseBlockToolbarPanel);
                        }
                    }
                });
            }
        },
    )
}

fn render_link_panel(
    ctx: &egui::Context,
    toolbar: Rect,
    target: &Target<'_>,
    recent_pages: &[RecentPage],
    view: &ContentView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    panel_area(
        ctx,
        BlockToolbarPanel::Link,
        toolbar,
        TOOLBAR_LINK_PANEL_WIDTH,
        TOOLBAR_LINK_PANEL_HEIGHT,
        palette,
        |ui| {
            let mut value = view.inline_link_input.clone();
            let field = ui.add(
                egui::TextEdit::singleline(&mut value)
                    .desired_width(f32::INFINITY)
                    .hint_text("Paste a link or search pages")
                    .font(FontId::proportional(FONT_ROW))
                    .text_color(palette.text),
            );
            if field.changed() {
                commands.push(Command::SetInlineLinkInput(value.clone()));
            }
            let apply = ui.add(primary_button_auto("Apply link", palette)).clicked()
                || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if apply && !value.trim().is_empty() {
                apply_link(target, value.trim(), commands);
                commands.push(Command::CloseBlockToolbarPanel);
            }
            ui.add_space(SPACE_8);
            ui.label(
                egui::RichText::new("Recent pages")
                    .size(FONT_MICRO)
                    .color(palette.muted),
            );
            for (id, title, icon) in recent_pages {
                if page_menu_row(ui, icon, title, palette).clicked() {
                    apply_link(target, &format!("ion://page/{id}"), commands);
                    commands.push(Command::CloseBlockToolbarPanel);
                }
            }
        },
    )
}

fn apply_link(target: &Target<'_>, url: &str, commands: &mut Vec<Command>) {
    match target {
        Target::Blocks(_) => commands.push(Command::SetSelectedBlocksLink(url.to_string())),
        Target::Text(block, text) => {
            commands.push(Command::SetBlockTextLink {
                block: block.id.clone(),
                start: text.start,
                end: text.end,
                url: url.to_string(),
            });
        }
    }
}

fn render_comment_panel(
    ctx: &egui::Context,
    toolbar: Rect,
    target: &Target<'_>,
    view: &ContentView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    panel_area(
        ctx,
        BlockToolbarPanel::Comment,
        toolbar,
        TOOLBAR_COMMENT_PANEL_WIDTH,
        TOOLBAR_COMMENT_PANEL_HEIGHT,
        palette,
        |ui| {
            let mut value = view.inline_comment_input.clone();
            let enter_new_line = view.settings.device.enter_new_line;
            let field = ui.add(
                egui::TextEdit::multiline(&mut value)
                    .return_key(crate::ui::composer::composer_return_key(enter_new_line))
                    .desired_width(f32::INFINITY)
                    .desired_rows(2)
                    .hint_text("Add a comment…")
                    .font(FontId::proportional(FONT_ROW))
                    .text_color(palette.text),
            );
            let has_text = !value.trim().is_empty();
            let send_with_key =
                has_text && crate::ui::composer::submit_pressed(&field, enter_new_line);
            if field.changed() {
                commands.push(Command::SetInlineCommentInput(value));
            }
            let attach_id = egui::Id::unique("inline_comment_attach_open");
            let mut attach_open =
                ctx.data(|data| data.get_temp::<bool>(attach_id).unwrap_or(false));
            ui.horizontal(|ui| {
                if icon_button(ui, SELECTION_BUTTON_SIZE, palette, draw_link)
                    .on_hover_text("Attach a file")
                    .clicked()
                {
                    attach_open = !attach_open;
                }
                if icon_button(ui, SELECTION_BUTTON_SIZE, palette, draw_person)
                    .on_hover_text("Mention a person")
                    .clicked()
                {
                    commands.push(Command::ToggleInlineCommentMentions);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if send_button(ui, SELECTION_BUTTON_SIZE, palette, has_text).clicked()
                        || send_with_key
                    {
                        // Re-publish the target in the same batch: the panel
                        // can outlive a click that cleared the stored inline
                        // selection, and the send must still know its range.
                        match target {
                            Target::Text(block, text) => {
                                commands.push(Command::SetInlineSelection {
                                    block: block.id.clone(),
                                    start: text.start,
                                    end: text.end,
                                });
                            }
                            Target::Blocks(blocks) => {
                                if let Some((block, range)) = blocks.first() {
                                    commands.push(Command::SetInlineSelection {
                                        block: block.id.clone(),
                                        start: range.start,
                                        end: range.end,
                                    });
                                }
                            }
                        }
                        commands.push(Command::AddInlineComment);
                    }
                });
            });
            ctx.data_mut(|data| data.insert_temp(attach_id, attach_open));
            if attach_open {
                let mut path = view.inline_comment_attachment.clone();
                let response = ui.add(
                    egui::TextEdit::singleline(&mut path)
                        .desired_width(f32::INFINITY)
                        .hint_text("File path to attach")
                        .font(FontId::proportional(FONT_ROW))
                        .text_color(palette.text),
                );
                if response.changed() {
                    commands.push(Command::SetInlineCommentAttachment(path));
                }
            }
            if view.inline_comment_mention_open {
                for member in view.sharing.members.iter().take(8) {
                    if menu_row(ui, &member.name, palette).clicked() {
                        commands.push(Command::MentionInlineComment(member.name.clone()));
                    }
                }
            }
            if let Some(status) = &view.inline_comment_status {
                ui.label(
                    egui::RichText::new(status)
                        .size(FONT_MICRO)
                        .color(palette.muted),
                );
            }
        },
    )
}

fn render_react_panel(
    ctx: &egui::Context,
    toolbar: Rect,
    target: &Target<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    panel_area(
        ctx,
        BlockToolbarPanel::React,
        toolbar,
        TOOLBAR_REACT_PANEL_WIDTH,
        TOOLBAR_REACT_PANEL_HEIGHT,
        palette,
        |ui| {
            let query_id = egui::Id::unique("reaction_query");
            let category_id = egui::Id::unique("reaction_category");
            let mut query = ctx.data(|data| data.get_temp::<String>(query_id).unwrap_or_default());
            let category = ctx
                .data(|data| data.get_temp::<EmojiCategory>(category_id))
                .unwrap_or(EmojiCategory::People);
            let out = picker_content(
                ui,
                &mut query,
                None,
                &[],
                &[],
                category,
                TOOLBAR_REACT_GRID_HEIGHT,
                palette,
                false,
            );
            if out.query_changed {
                ctx.data_mut(|data| data.insert_temp(query_id, query.clone()));
            }
            if out.category != category {
                ctx.data_mut(|data| data.insert_temp(category_id, out.category));
            }
            if let Some(emoji) = out.picked {
                match target {
                    Target::Blocks(_) => {
                        commands.push(Command::ToggleSelectedBlocksReaction(emoji))
                    }
                    Target::Text(block, text) => commands.push(Command::ToggleBlockReaction {
                        block: block.id.clone(),
                        start: text.start,
                        end: text.end,
                        emoji,
                    }),
                }
                commands.push(Command::CloseBlockToolbarPanel);
            }
        },
    )
}

fn render_more_panel(
    ctx: &egui::Context,
    toolbar: Rect,
    target: &Target<'_>,
    text_range: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    panel_area(
        ctx,
        BlockToolbarPanel::More,
        toolbar,
        TOOLBAR_MORE_PANEL_WIDTH,
        TOOLBAR_MORE_PANEL_HEIGHT,
        palette,
        |ui| {
            let row = |ui: &mut egui::Ui, label: &str| menu_row(ui, label, palette).clicked();
            if row(ui, "Clear formatting") {
                match target {
                    Target::Blocks(_) => commands.push(Command::ClearSelectedBlocksFormatting),
                    Target::Text(block, text) => {
                        commands.push(Command::ClearBlockTextFormatting {
                            block: block.id.clone(),
                            start: text.start,
                            end: text.end,
                        });
                    }
                }
                commands.push(Command::CloseBlockToolbarPanel);
            }
            if row(ui, "Add link…") {
                open_text_panel(target, BlockToolbarPanel::Link, commands);
            }
            if row(ui, "Comment…") {
                open_text_panel(target, BlockToolbarPanel::Comment, commands);
            }
            if row(ui, "React…") {
                open_text_panel(target, BlockToolbarPanel::React, commands);
            }
            if row(ui, "Copy") {
                match target {
                    Target::Blocks(_) => commands.push(Command::CopyBlockSelection),
                    Target::Text(block, text) => commands.push(Command::CopyBlockText {
                        block: block.id.clone(),
                        start: text.start,
                        end: text.end,
                    }),
                }
                commands.push(Command::CloseBlockToolbarPanel);
            }
            match target {
                Target::Blocks(_) => {
                    if !text_range && row(ui, "Duplicate") {
                        commands.push(Command::DuplicateBlockSelection);
                        commands.push(Command::CloseBlockToolbarPanel);
                    }
                    if row(
                        ui,
                        if text_range {
                            "Delete selected text"
                        } else {
                            "Delete"
                        },
                    ) {
                        commands.push(Command::DeleteBlockSelection);
                        commands.push(Command::CloseBlockToolbarPanel);
                    }
                }
                Target::Text(block, _) => {
                    if row(ui, "Delete block") {
                        commands.push(Command::DeleteBlock(block.id.clone()));
                        commands.push(Command::CloseBlockToolbarPanel);
                    }
                }
            }
        },
    )
}

fn menu_row(ui: &mut egui::Ui, label: &str, palette: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), MENU_ROW_HEIGHT),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    ui.painter().text(
        rect.min + Vec2::new(SPACE_8, MENU_ROW_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(MENU_TEXT_SIZE),
        palette.text,
    );
    response
}

fn page_menu_row(ui: &mut egui::Ui, icon: &str, title: &str, palette: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), MENU_ROW_HEIGHT),
        Sense::click(),
    );
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(MENU_ROW_RADIUS), palette.hover);
    }
    draw_page_icon(
        ui.painter(),
        Rect::from_min_size(
            rect.min + Vec2::new(SPACE_8, (MENU_ROW_HEIGHT - SPACE_16) / 2.0),
            Vec2::splat(SPACE_16),
        ),
        &page_icon_letter(icon, title),
        palette,
        false,
    );
    ui.painter().text(
        rect.min + Vec2::new(SPACE_28, MENU_ROW_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(MENU_TEXT_SIZE),
        palette.text,
    );
    response
}

fn kind_glyph(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Paragraph => "T",
        BlockKind::Heading1 => "H1",
        BlockKind::Heading2 => "H2",
        BlockKind::Heading3 => "H3",
        BlockKind::Heading4 => "H4",
        BlockKind::Bulleted => "*",
        BlockKind::Numbered => "1.",
        BlockKind::Todo => "[ ]",
        BlockKind::Toggle => ">",
        BlockKind::Code => "</>",
        BlockKind::Quote => "\"",
        BlockKind::Callout => "!",
        BlockKind::Divider => "---",
        BlockKind::Table => "Tb",
        BlockKind::TableRow => "R",
        BlockKind::ChildPage => "P",
        BlockKind::ColumnList => "[c]",
        BlockKind::Column => "c",
        BlockKind::Image => "▧",
        BlockKind::Unsupported => "?",
    }
}
