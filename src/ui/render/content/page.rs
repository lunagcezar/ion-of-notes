//! Page header, breadcrumbs and page body entry point.

use crate::i18n;
use crate::model::{Block, BlockKind, Workspace};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::HashMap;

use super::super::super::commands::{Command, FontStyle, SidebarCmd};
use super::super::super::icons::{
    draw_arrow_right, draw_close, draw_comment, draw_ellipsis, draw_emoji, draw_image, draw_lines,
    draw_link, draw_page_icon, draw_pen, draw_plus, draw_share, draw_star, glyph_button,
    page_icon_letter,
};
use super::super::super::palette::{Palette, strong_font};
use super::super::super::view::ViewState;
use super::super::database::render_database;
use super::super::library::render_library;
use super::blocks::{TextSelection, paint_block_selection, render_block};
use super::heights::HeightIndex;
use super::page_comments::{
    CommentComposerContext, render_block_comments_popup, render_comment_composer,
    render_comment_rows,
};
use super::toolbar::render_block_toolbar;
use crate::ui::constants::{
    BLOCK_CONTROL_GAP, BLOCK_CONTROL_WIDTH, BLOCK_GAP, BLOCK_HEADING_GAP, BLOCK_ROW_HEIGHT,
    BREADCRUMB_ACTION_HEIGHT, BREADCRUMB_ACTION_SIZE, BREADCRUMB_GAP, BREADCRUMB_HEIGHT,
    BREADCRUMB_ICON_SIZE, BREADCRUMB_LABEL_MAX_WIDTH, BREADCRUMB_PADDING, CONTENT_BOTTOM_SPACE,
    CONTENT_COLUMN_MAX, CONTENT_COLUMN_MIN, CONTENT_GUTTER, CONTENT_SIDE_MARGIN, CONTENT_TOP_SPACE,
    FLOATING_CONTROL_INSET, FLOATING_CONTROL_SIZE, FLOATING_LINES_SIZE, FLOATING_LINES_TOP,
    FONT_CAPTION, FONT_PAGE_TITLE, FONT_ROW, ICON_RADIUS, ICON_SIZE, PAGE_COVER_HEIGHT,
    PAGE_DISCUSSION_GAP, PAGE_ICON_RADIUS, PAGE_ICON_SIZE, PAGE_TITLE_BOTTOM, PAGE_TITLE_GAP,
    PAGE_TOC_GAP, SPACE_2, SPACE_4, SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_16,
    SPACE_18, SPACE_20, SPACE_22, SPACE_24, SPACE_26, SPACE_36, STROKE_HAIRLINE,
};
pub(crate) fn render_content(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let _span = tracing::trace_span!("ui.render_content").entered();
    // Compact breadcrumb bar (spec-013).
    let full_width = ui.available_width();
    let column_width = if view.settings.full_width {
        (full_width - CONTENT_SIDE_MARGIN).max(CONTENT_COLUMN_MIN)
    } else {
        (full_width - CONTENT_SIDE_MARGIN).clamp(CONTENT_COLUMN_MIN, CONTENT_COLUMN_MAX)
    };
    let gutter = CONTENT_GUTTER;
    let pad = ((full_width - column_width) / 2.0 - gutter).max(0.0);
    let breadcrumb_pad = BREADCRUMB_PADDING;
    ui.vertical(|ui| {
        ui.add_space(SPACE_2);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), BREADCRUMB_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = BREADCRUMB_GAP;
                ui.add_space(breadcrumb_pad);
                if !view.sidebar_open
                    && glyph_button(ui, Vec2::splat(SPACE_20), palette, draw_arrow_right)
                        .on_hover_text("Show sidebar")
                        .clicked()
                {
                    commands.push(Command::Sidebar(SidebarCmd::Toggle));
                }
                let mut crumbs = crumb_chain(ws, &view.current_page);
                if crumbs.is_empty() {
                    crumbs.push((String::new(), "Workspace".to_string()));
                }
                if crumbs.len() == 1 {
                    crumbs.insert(0, (ws.settings.icon.clone(), ws.name.clone()));
                }
                if view.library_open {
                    crumbs = vec![(String::new(), "Library".to_string())];
                }
                for (i, (icon, title)) in crumbs.iter().enumerate() {
                    if i > 0 {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(SPACE_12), Sense::hover());
                        draw_arrow_right(ui.painter(), rect, palette.muted);
                    }
                    breadcrumb_chip(ui, icon, title, palette);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_4;
                    ui.add_space(SPACE_14);
                    if glyph_button(
                        ui,
                        Vec2::new(BREADCRUMB_ACTION_SIZE, BREADCRUMB_ACTION_HEIGHT),
                        palette,
                        draw_ellipsis,
                    )
                    .on_hover_text("Page settings and actions")
                    .clicked()
                    {
                        commands.push(Command::OpenPageActions);
                    }
                    if !view.library_open
                        && glyph_button(
                            ui,
                            Vec2::new(BREADCRUMB_ACTION_SIZE, BREADCRUMB_ACTION_HEIGHT),
                            palette,
                            draw_star,
                        )
                        .clicked()
                    {
                        commands.push(Command::Sidebar(SidebarCmd::ToggleFavorite(
                            view.current_page.clone(),
                        )));
                    }
                    if glyph_button(
                        ui,
                        Vec2::new(BREADCRUMB_ACTION_SIZE, BREADCRUMB_ACTION_HEIGHT),
                        palette,
                        draw_link,
                    )
                    .clicked()
                    {
                        commands.push(Command::OpenShare);
                    }
                    let share = ui.add(
                        egui::Button::new(
                            egui::RichText::new(i18n::t("share"))
                                .size(FONT_ROW)
                                .color(palette.text),
                        )
                        .frame(false),
                    );
                    if share.clicked() {
                        commands.push(Command::OpenShare);
                    }
                    if glyph_button(
                        ui,
                        Vec2::new(SPACE_20, BREADCRUMB_ACTION_HEIGHT),
                        palette,
                        draw_share,
                    )
                    .clicked()
                    {
                        commands.push(Command::OpenShare);
                    }
                });
            },
        );
        ui.add_space(SPACE_2);
    });
    ui.separator();

    if view.library_open {
        render_library(ui, ws, view, palette, commands);
    } else {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space(pad);
                    ui.vertical(|ui| {
                        ui.set_width(column_width + gutter);
                        ui.add_space(CONTENT_TOP_SPACE);
                        render_page(ui, ws, view, column_width, gutter, palette, commands);
                        ui.add_space(CONTENT_BOTTOM_SPACE);
                    });
                });
            });
    }

    // Floating controls on the right edge of the content, as in the pictures.
    let screen = ui.ctx().viewport_rect();
    let lines_center = Pos2::new(
        screen.right() - FLOATING_CONTROL_INSET,
        screen.top() + FLOATING_LINES_TOP,
    );
    draw_lines(
        ui.painter(),
        Rect::from_center_size(lines_center, Vec2::splat(FLOATING_LINES_SIZE)),
        palette.muted,
    );
    let button_center = Pos2::new(
        screen.right() - FLOATING_CONTROL_INSET,
        screen.bottom() - FLOATING_CONTROL_INSET,
    );
    ui.painter()
        .circle_filled(button_center, FLOATING_CONTROL_SIZE, palette.hover);
    ui.painter().circle_stroke(
        button_center,
        FLOATING_CONTROL_SIZE,
        Stroke::new(STROKE_HAIRLINE, palette.border),
    );
    draw_pen(
        ui.painter(),
        Rect::from_center_size(button_center, Vec2::splat(FLOATING_CONTROL_SIZE)),
        palette.text,
    );
}

/// Titles and icons from the root page down to the current page. Keeping the
/// icons here means breadcrumbs show the same customization as the sidebar.
fn crumb_chain(ws: &Workspace, id: &str) -> Vec<(String, String)> {
    let mut chain = Vec::new();
    let mut cursor = Some(id.to_string());
    let mut guard = 0;
    while let Some(current) = cursor {
        guard += 1;
        if guard > 32 {
            break;
        }
        match ws.page(&current) {
            Some(page) => {
                chain.push((page.icon.clone(), page.title.clone()));
                cursor = page.parent.clone();
            }
            None => break,
        }
    }
    chain.reverse();
    chain
}

/// Body font for a block, honouring the Appearance & layout choices (spec-013).
pub(super) fn body_font(view: &ViewState, size: f32) -> FontId {
    let size = if view.settings.small_text {
        size * 0.85
    } else {
        size
    };
    match view.settings.font_style {
        FontStyle::Default => FontId::proportional(size),
        FontStyle::Serif => FontId::new(size, FontFamily::Name("Serif".into())),
        FontStyle::Mono => FontId::monospace(size),
    }
}

/// Render a compact breadcrumb using the laid-out label's width.
pub fn breadcrumb_chip(
    ui: &mut egui::Ui,
    icon: &str,
    text: &str,
    palette: &Palette,
) -> egui::Response {
    let label = egui::WidgetText::from(egui::RichText::new(text).size(FONT_ROW)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        BREADCRUMB_LABEL_MAX_WIDTH,
        egui::FontSelection::Default,
    );
    let width = BREADCRUMB_ICON_SIZE + label.size().x + 2.0 * SPACE_6 + SPACE_4;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, SPACE_20), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ICON_RADIUS), palette.hover);
    }
    draw_page_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(
                rect.left() + SPACE_6 + BREADCRUMB_ICON_SIZE / 2.0,
                rect.center().y,
            ),
            Vec2::splat(BREADCRUMB_ICON_SIZE),
        ),
        &page_icon_letter(icon, text),
        palette,
        false,
    );
    let truncated = label.elided;
    ui.painter().galley(
        Pos2::new(
            rect.left() + SPACE_6 + BREADCRUMB_ICON_SIZE + SPACE_4,
            rect.center().y - label.size().y / 2.0,
        ),
        label,
        palette.text,
    );
    if truncated {
        response.on_hover_text(text)
    } else {
        response
    }
}

fn header_action(
    ui: &mut egui::Ui,
    icon: fn(&egui::Painter, Rect, Color32),
    label: String,
    palette: &Palette,
) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label, FontId::proportional(FONT_CAPTION), palette.muted);
    let size = Vec2::new(SPACE_18 + SPACE_4 + galley.size().x + SPACE_6, SPACE_22);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ICON_RADIUS), palette.hover);
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + SPACE_10, rect.center().y),
        Vec2::splat(SPACE_16),
    );
    icon(
        ui.painter(),
        icon_rect,
        if response.hovered() {
            palette.text
        } else {
            palette.muted
        },
    );
    ui.painter().galley(
        Pos2::new(
            rect.left() + SPACE_22,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        if response.hovered() {
            palette.text
        } else {
            palette.muted
        },
    );
    response
}

// ---- Page -----------------------------------------------------------------

/// One subpage row inside a `ChildPage` marker run.
fn render_subpage_row(
    ui: &mut egui::Ui,
    subpages: &HashMap<String, (String, String)>,
    block: &Block,
    width: f32,
    selected: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<Rect> {
    let (title, icon) = subpages.get(&block.text)?;
    let indent = 2.0 * BLOCK_CONTROL_WIDTH + BLOCK_CONTROL_GAP;
    let width = width - indent;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, BLOCK_ROW_HEIGHT), Sense::click());
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ICON_RADIUS), palette.hover);
        }
        if selected {
            paint_block_selection(ui, rect, palette);
        }
        let icon_rect = Rect::from_min_size(
            rect.min + Vec2::new(SPACE_8, (BLOCK_ROW_HEIGHT - ICON_SIZE) / 2.0),
            Vec2::splat(ICON_SIZE),
        );
        draw_page_icon(
            ui.painter(),
            icon_rect,
            &page_icon_letter(icon, title),
            palette,
            false,
        );
        ui.painter().text(
            rect.min + Vec2::new(SPACE_26, BLOCK_ROW_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(FONT_ROW),
            palette.text,
        );
        let delete_rect = Rect::from_center_size(
            Pos2::new(rect.right() - SPACE_12, rect.center().y),
            Vec2::splat(SPACE_18),
        );
        let delete = ui.interact(
            delete_rect,
            egui::Id::unique(("subpage-delete", block.text.as_str())),
            Sense::click(),
        );
        if response.hovered() || delete.hovered() {
            draw_close(ui.painter(), delete_rect, palette.muted);
        }
        if delete.clicked() {
            commands.push(Command::DeletePage(block.text.clone()));
        } else if response.clicked() {
            commands.push(Command::SelectPage(block.text.clone()));
        }
        selected.then_some(rect)
    })
    .inner
}

/// The trailing "Add a page" row of the last subpage list.
fn render_add_subpage_row(
    ui: &mut egui::Ui,
    width: f32,
    page_id: &str,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let indent = 2.0 * BLOCK_CONTROL_WIDTH + BLOCK_CONTROL_GAP;
    let width = width - indent;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, BLOCK_ROW_HEIGHT), Sense::click());
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ICON_RADIUS), palette.hover);
        }
        let plus_rect = Rect::from_min_size(
            rect.min + Vec2::new(SPACE_8, (BLOCK_ROW_HEIGHT - ICON_SIZE) / 2.0),
            Vec2::splat(ICON_SIZE),
        );
        draw_plus(ui.painter(), plus_rect, palette.muted);
        ui.painter().text(
            rect.min + Vec2::new(SPACE_26, BLOCK_ROW_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            i18n::t("add_subpage"),
            FontId::proportional(FONT_ROW),
            palette.muted,
        );
        if response.clicked() {
            commands.push(Command::NewPage(Some(page_id.to_string())));
        }
    });
}

pub(in crate::ui::render) fn render_page(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    width: f32,
    gutter: f32,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    // Cleared every frame; a focused block publishes itself again below. The
    // undo capture runs before rendering, so it sees the previous frame's
    // focused block (spec-183).
    ui.ctx().data_mut(|data| {
        data.remove_temp::<String>(egui::Id::unique("block_text_focus"));
    });
    let cursors_by_block = super::cursors::index_cursors(&view.remote_cursors, &view.current_page);
    let recent_pages: Vec<(String, String, String)> = ws
        .pages
        .iter()
        .take(8)
        .map(|page| (page.id.clone(), page.title.clone(), page.icon.clone()))
        .collect();
    let comment_counts = &view.comments.counts;
    let comment_marks = &view.comments.marks;
    let subpages: HashMap<String, (String, String)> = ws
        .pages
        .iter()
        .filter(|page| !page.trashed)
        .map(|page| (page.id.clone(), (page.title.clone(), page.icon.clone())))
        .collect();
    let Some(page) = ws.page_mut_untracked(&view.current_page) else {
        ui.label(
            egui::RichText::new("No page selected. Create one from the sidebar.")
                .color(palette.muted),
        );
        return;
    };

    // Big page icon and the very large bold title, aligned with the body text.
    // Clicking the icon opens the emoji / icon / upload picker (spec-013).
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(gutter);
        ui.vertical(|ui| {
            ui.set_width(width);
            if let Some(cover) = page.cover.clone()
                && let Some(asset) = super::super::super::image_asset::resolve(ui.ctx(), &cover)
            {
                let (cover_rect, _) =
                    ui.allocate_exact_size(Vec2::new(width, PAGE_COVER_HEIGHT), Sense::hover());
                super::super::super::image_asset::paint(ui.painter(), cover_rect, &asset);
                if ui.small_button(i18n::t("remove_cover")).clicked() {
                    commands.push(Command::RemovePageCover);
                }
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_6;
                if header_action(ui, draw_emoji, i18n::t("add_icon"), palette).clicked() {
                    commands.push(Command::OpenIconPicker);
                }
                let cover_label = if page.cover.is_some() {
                    i18n::t("change_cover")
                } else {
                    i18n::t("add_cover")
                };
                if header_action(ui, draw_image, cover_label, palette).clicked() {
                    commands.push(Command::PickPageCover);
                }
                if header_action(ui, draw_comment, i18n::t("add_comment_action"), palette).clicked()
                {
                    commands.push(Command::OpenPageComment);
                }
            });
            ui.add_space(SPACE_8);
            if !page.icon.trim().is_empty() {
                let (icon_rect, icon_response) =
                    ui.allocate_exact_size(Vec2::splat(PAGE_ICON_SIZE), Sense::click());
                draw_page_icon(
                    ui.painter(),
                    icon_rect,
                    &page_icon_letter(&page.icon, &page.title),
                    palette,
                    true,
                );
                if icon_response.hovered() {
                    ui.painter().rect_stroke(
                        icon_rect,
                        CornerRadius::same(PAGE_ICON_RADIUS),
                        Stroke::new(STROKE_HAIRLINE, palette.border),
                        egui::StrokeKind::Inside,
                    );
                }
                if icon_response.on_hover_text("Change icon").clicked() {
                    commands.push(Command::OpenIconPicker);
                }
                ui.add_space(PAGE_TITLE_GAP);
            }
            let _ = ui.add(
                egui::TextEdit::singleline(&mut page.title)
                    .font(strong_font(FONT_PAGE_TITLE))
                    .frame(egui::Frame::NONE)
                    .desired_width(width)
                    .text_color(palette.text)
                    .hint_text("Untitled"),
            );
            ui.add_space(PAGE_TITLE_BOTTOM);
        });
    });

    if view.discussion_page.is_none()
        && (view.page_comment_open || view.comments.has_page_comments())
    {
        ui.horizontal(|ui| {
            ui.add_space(gutter);
            ui.vertical(|ui| {
                ui.set_width(width);
                render_comment_rows(ui, &view.comments.page_rows, view, palette, commands);
                render_comment_composer(
                    ui,
                    view,
                    view.comment_input.clone(),
                    Command::SetCommentInput,
                    palette,
                    commands,
                    &CommentComposerContext::PageBody { page_id: &page.id },
                );
            });
        });
    }

    if page.show_toc {
        let headings: Vec<(String, BlockKind)> = page
            .headings()
            .into_iter()
            .map(|block| (block.text.clone(), block.kind))
            .collect();
        ui.horizontal(|ui| {
            ui.add_space(gutter);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.label(
                    egui::RichText::new(i18n::t("table_of_contents"))
                        .size(FONT_CAPTION)
                        .strong()
                        .color(palette.muted),
                );
                if headings.is_empty() {
                    ui.label(
                        egui::RichText::new("Add a heading to build the table of contents.")
                            .size(FONT_CAPTION)
                            .color(palette.muted),
                    );
                }
                for (text, kind) in &headings {
                    let indent = match kind {
                        BlockKind::Heading2 => SPACE_12,
                        BlockKind::Heading3 => SPACE_24,
                        BlockKind::Heading4 => SPACE_36,
                        _ => 0.0,
                    };
                    ui.horizontal(|ui| {
                        ui.add_space(indent);
                        ui.label(
                            egui::RichText::new(text)
                                .size(FONT_CAPTION)
                                .color(palette.accent),
                        );
                    });
                }
            });
        });
        ui.add_space(PAGE_TOC_GAP);
    }

    let mut numbered: usize = 0;
    let block_count = page.blocks.len();
    let viewport = ui.clip_rect();
    let overscan = (viewport.height() * 1.5).max(400.0);
    let interactive = view.block_drag_anchor.is_some() || view.drag_from.is_some();
    let mut drag_anchor = view.block_drag_anchor.clone();
    let mut row_positions = Vec::new();
    let mut selection_rect: Option<Rect> = None;
    let mut text_selection: Option<TextSelection> = None;
    let mut index = HeightIndex::sync(ui.ctx(), &page.id, &page.blocks);

    if !interactive
        && view.focus_block.is_none()
        && view.slash_for.is_none()
        && view.page_selection.is_empty()
    {
        // Normal viewing: jump to the visible window through the height tree,
        // render only that window, and represent the rest with one leading and
        // one trailing space.
        let content_top = ui.cursor().top();
        let target = viewport.top() - overscan - content_top;
        let start = index.start_index(target);
        let leading = index.prefix(start);
        if leading > 0.0 {
            ui.add_space(leading);
        }
        numbered = index.numbered_before(start);
        let current_page_id = page.id.clone();
        let mut cursor = start;
        while cursor < block_count && ui.cursor().top() <= viewport.bottom() + overscan {
            let first_subpage = cursor == 0 || !page.blocks[cursor - 1].kind.is_child_page();
            let comment_count = comment_counts
                .get(&page.blocks[cursor].id)
                .copied()
                .unwrap_or(0);
            let block_marks = comment_marks
                .get(&page.blocks[cursor].id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let block = &mut page.blocks[cursor];
            if block.kind.is_child_page() {
                if first_subpage {
                    ui.add_space(SPACE_6);
                }
                let before = ui.cursor().top();
                render_subpage_row(ui, &subpages, block, width, false, palette, commands);
                if cursor + 1 == block_count {
                    render_add_subpage_row(ui, width, &current_page_id, palette, commands);
                }
                let content_height = (ui.cursor().top() - before).max(0.0);
                row_positions.push((cursor, egui::Rangef::new(before, ui.cursor().top())));
                index.update(cursor, block, content_height);
                ui.add_space(SPACE_2);
                cursor += 1;
                continue;
            }
            if block.kind.is_heading() {
                ui.add_space(BLOCK_HEADING_GAP);
            }
            let before = ui.cursor().top();
            let selected = render_block(
                ui,
                block,
                cursor,
                &mut numbered,
                width,
                gutter,
                view,
                &cursors_by_block,
                palette,
                commands,
                block_count,
                comment_count,
                block_marks,
            );
            if selected.crossed_row {
                drag_anchor = Some(block.id.clone());
            }
            row_positions.push((cursor, egui::Rangef::new(before, ui.cursor().top())));
            if let Some(rect) = selected.page_rect {
                selection_rect = Some(selection_rect.map_or(rect, |union| union.union(rect)));
            }
            if let Some(text) = selected.text {
                text_selection = Some(text);
            }
            let content_height = (ui.cursor().top() - before).max(0.0);
            index.update(cursor, block, content_height);
            ui.add_space(BLOCK_GAP);
            cursor += 1;
        }
        let trailing = index.total() - index.prefix(cursor);
        if trailing > 0.0 {
            ui.add_space(trailing);
        }
    } else {
        // Selection, drag, focus and slash menus need every block present so
        // interaction targets cannot be skipped.
        let current_page_id = page.id.clone();
        for cursor in 0..block_count {
            let first_subpage = cursor == 0 || !page.blocks[cursor - 1].kind.is_child_page();
            let comment_count = comment_counts
                .get(&page.blocks[cursor].id)
                .copied()
                .unwrap_or(0);
            let block_marks = comment_marks
                .get(&page.blocks[cursor].id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let block = &mut page.blocks[cursor];
            if block.kind.is_child_page() {
                if first_subpage {
                    ui.add_space(SPACE_6);
                }
                let before = ui.cursor().top();
                if let Some(rect) = render_subpage_row(
                    ui,
                    &subpages,
                    block,
                    width,
                    view.page_selection.contains(&block.id),
                    palette,
                    commands,
                ) {
                    selection_rect = Some(selection_rect.map_or(rect, |union| union.union(rect)));
                }
                if cursor + 1 == block_count {
                    render_add_subpage_row(ui, width, &current_page_id, palette, commands);
                }
                let content_height = (ui.cursor().top() - before).max(0.0);
                row_positions.push((cursor, egui::Rangef::new(before, ui.cursor().top())));
                index.update(cursor, block, content_height);
                ui.add_space(SPACE_2);
                continue;
            }
            if block.kind.is_heading() {
                ui.add_space(BLOCK_HEADING_GAP);
            }
            let before = ui.cursor().top();
            let selected = render_block(
                ui,
                block,
                cursor,
                &mut numbered,
                width,
                gutter,
                view,
                &cursors_by_block,
                palette,
                commands,
                block_count,
                comment_count,
                block_marks,
            );
            if selected.crossed_row {
                drag_anchor = Some(block.id.clone());
            }
            row_positions.push((cursor, egui::Rangef::new(before, ui.cursor().top())));
            if let Some(rect) = selected.page_rect {
                selection_rect = Some(selection_rect.map_or(rect, |union| union.union(rect)));
            }
            if let Some(text) = selected.text {
                text_selection = Some(text);
            }
            let content_height = (ui.cursor().top() - before).max(0.0);
            index.update(cursor, block, content_height);
            ui.add_space(BLOCK_GAP);
        }
    }
    index.save(ui.ctx());
    if let Some(anchor) = &drag_anchor {
        let finished = !ui.input(|input| input.pointer.primary_down());
        let pointer = ui.ctx().pointer_interact_pos();
        let target = pointer
            .and_then(|pointer| {
                let y = viewport.y_range().clamp(pointer.y);
                row_positions
                    .iter()
                    .min_by(|(_, a), (_, b)| {
                        (a.clamp(y) - y).abs().total_cmp(&(b.clamp(y) - y).abs())
                    })
                    .map(|(index, _)| page.blocks[*index].id.clone())
            })
            .unwrap_or_else(|| anchor.clone());
        let changed = view.page_selection.first().is_none_or(|id| {
            if id == anchor {
                view.page_selection.last() != Some(&target)
            } else {
                id != &target || view.page_selection.last() != Some(anchor)
            }
        });
        if changed || finished || view.block_drag_anchor.is_none() {
            commands.push(Command::DragBlockSelection {
                anchor: anchor.clone(),
                target,
                finished,
            });
        }
        if !finished && let Some(pointer) = pointer {
            let edge = egui::Rangef::new(viewport.top() + SPACE_24, viewport.bottom() - SPACE_24);
            let scroll = (edge.clamp(pointer.y) - pointer.y).clamp(-SPACE_24, SPACE_24);
            if scroll != 0.0 {
                ui.scroll_with_delta(Vec2::new(0.0, scroll));
                ui.ctx().request_repaint();
            }
        }
        text_selection = None;
    }

    if let Some(block_id) = view.open_comment_block.clone()
        && let Some(anchor) = ui.ctx().data(|data| {
            data.get_temp::<Rect>(egui::Id::unique((
                "block_comment_anchor",
                block_id.as_str(),
            )))
        })
    {
        render_block_comments_popup(
            ui.ctx(),
            &block_id,
            anchor,
            &view.comments,
            view,
            palette,
            commands,
            view.open_comment_focus.as_deref(),
        );
    }

    if !view.page_selection.is_empty()
        && ui.memory(|memory| memory.focused().is_none())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::C))
    {
        commands.push(Command::CopyBlockSelection);
    }
    if !view.page_selection.is_empty()
        && ui.memory(|memory| memory.focused().is_none())
        && ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
        })
    {
        commands.push(Command::DeleteBlockSelection);
    }
    let clicked = ui.input(|i| i.pointer.any_click());
    // The caret/selection anchor is authoritative while a text toolbar or one
    // of its panels is open (spec-162). The toolbar renders before the outside
    // click is evaluated so a button click can never be lost (spec-177).
    let anchor = if !view.page_selection.is_empty() {
        selection_rect.filter(|rect| rect.intersects(viewport))
    } else if view.inline_selection.is_some()
        || view.block_toolbar_panel.is_some()
        || text_selection.is_some()
    {
        ui.ctx()
            .data(|data| data.get_temp(egui::Id::unique("block_text_anchor")))
    } else {
        None
    }
    .or_else(|| text_selection.as_ref().map(|text| text.rect));
    let toolbar_rect = if let Some(anchor) = anchor
        && !view.lock_page
        && drag_anchor.is_none()
    {
        render_block_toolbar(
            ui.ctx(),
            anchor,
            viewport,
            &page.blocks,
            &recent_pages,
            text_selection.as_ref(),
            view,
            palette,
            commands,
        )
    } else {
        if view.block_toolbar_panel.is_some() {
            commands.push(Command::CloseBlockToolbarPanel);
        }
        None
    };
    let inside_toolbar = clicked
        && toolbar_rect.is_some()
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pointer| toolbar_rect.is_some_and(|rect| rect.contains(pointer)));
    if clicked && !inside_toolbar && text_selection.is_none() && view.inline_selection.is_some() {
        commands.push(Command::ClearInlineSelection);
    }

    // Clicking the empty space after the last block appends one implicitly.
    ui.horizontal(|ui| {
        ui.add_space(gutter);
        let (_, response) = ui.allocate_exact_size(Vec2::new(width, SPACE_24), Sense::click());
        if response.clicked() {
            commands.push(Command::AppendBlock);
        }
    });

    if !page.rows.is_empty() || page.title == "Tasks" {
        ui.add_space(PAGE_DISCUSSION_GAP);
        render_database(ui, page, view, width, gutter, palette, commands);
    }
}
