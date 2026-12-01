//! Page header, breadcrumbs and page body entry point.

use crate::i18n;
use crate::model::{Block, BlockKind, Workspace};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::{HashMap, HashSet};

use super::super::super::commands::{Command, FontStyle, SidebarCmd};
use super::super::super::emoji_categories::EmojiCategory;
use super::super::super::emoji_picker::picker_content;

use super::super::super::format::format_timestamp;
use super::super::super::icons::{
    draw_attachment, draw_close, draw_comment, draw_ellipsis, draw_emoji, draw_glyph_centered,
    draw_image, draw_lines, draw_link, draw_mention, draw_page_icon, draw_pen, draw_plus,
    draw_share, draw_star, glyph_button, icon_button, page_icon_letter, send_button,
};
use super::super::super::palette::{Palette, strong_font};
use super::super::super::view::ViewState;
use super::super::database::render_database;
use super::super::library::render_library;
use super::blocks::{TextSelection, render_block};
use super::heights::HeightIndex;
use super::toolbar::render_block_toolbar;
use crate::ui::comments::{InlineCommentView, ordered_comments, page_comment_views};
use crate::ui::constants::{
    BLOCK_CONTROL_GAP, BLOCK_CONTROL_WIDTH, BLOCK_GAP, BLOCK_HEADING_GAP, BLOCK_ROW_HEIGHT,
    BREADCRUMB_ACTION_HEIGHT, BREADCRUMB_ACTION_SIZE, BREADCRUMB_GAP, BREADCRUMB_HEIGHT,
    BREADCRUMB_ICON_INSET, BREADCRUMB_ICON_SIZE, BREADCRUMB_LABEL_INSET, BREADCRUMB_PADDING,
    CONTENT_BOTTOM_SPACE, CONTENT_COLUMN_MAX, CONTENT_COLUMN_MIN, CONTENT_GUTTER,
    CONTENT_SIDE_MARGIN, CONTENT_TOP_SPACE, FLOATING_CONTROL_INSET, FLOATING_CONTROL_SIZE,
    FLOATING_LINES_SIZE, FLOATING_LINES_TOP, FONT_BODY, FONT_CAPTION, FONT_MICRO, FONT_PAGE_TITLE,
    FONT_ROW, FONT_SUBTITLE, ICON_SIZE, PAGE_COVER_HEIGHT, PAGE_DISCUSSION_GAP, PAGE_ICON_RADIUS,
    PAGE_ICON_SIZE, PAGE_TITLE_BOTTOM, PAGE_TITLE_GAP, PAGE_TOC_GAP, POPOVER_RADIUS, SPACE_2,
    SPACE_4, SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_16, SPACE_18, SPACE_20,
    SPACE_22, SPACE_24, SPACE_26, SPACE_28, SPACE_32, SPACE_36, STROKE_HAIRLINE,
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
                if !view.sidebar_open && ui.add(egui::Button::new(">").frame(false)).clicked() {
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
                        ui.label(egui::RichText::new("›").color(palette.muted));
                    }
                    crumb(ui, icon, title, palette);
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

fn crumb(ui: &mut egui::Ui, icon: &str, text: &str, palette: &Palette) -> egui::Response {
    let width = BREADCRUMB_ICON_SIZE + SPACE_8 + text.chars().count() as f32 * SPACE_8 + SPACE_10;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, SPACE_20), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), palette.hover);
    }
    draw_page_icon(
        ui.painter(),
        Rect::from_min_size(
            rect.min + Vec2::new(BREADCRUMB_ICON_INSET, BREADCRUMB_ICON_INSET),
            Vec2::splat(BREADCRUMB_ICON_SIZE),
        ),
        &page_icon_letter(icon, text),
        palette,
        false,
    );
    ui.painter().text(
        rect.min + Vec2::new(BREADCRUMB_LABEL_INSET, SPACE_10),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(FONT_ROW),
        palette.text,
    );
    response
}

// ---- Comments --------------------------------------------------------------

/// Per-surface composer options: what to send, where, and which links to show.
struct CommentComposer<'a> {
    hint: &'a str,
    send: Command,
    page_id: &'a str,
    show_discussion: bool,
    show_cancel: bool,
    show_attachment: bool,
    show_mentions: bool,
    pages: &'a [(String, String)],
    status: Option<&'a str>,
}

fn render_comment_composer(
    ui: &mut egui::Ui,
    view: &ViewState,
    input: String,
    set_input: fn(String) -> Command,
    palette: &Palette,
    commands: &mut Vec<Command>,
    options: &CommentComposer<'_>,
) {
    let CommentComposer {
        hint,
        send,
        page_id,
        show_discussion,
        show_cancel,
        show_attachment,
        show_mentions,
        pages,
        status,
    } = options;
    ui.add_space(SPACE_8);
    if !page_id.is_empty() && view.reply_to.is_some() {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("↳ {}", i18n::t("replying_to_comment")))
                    .size(FONT_CAPTION)
                    .color(palette.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, SPACE_16, palette, draw_close).clicked() {
                    commands.push(Command::CancelReply);
                }
            });
        });
        ui.add_space(SPACE_6);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_12;
        let (avatar, _) = ui.allocate_exact_size(Vec2::splat(SPACE_32), Sense::hover());
        ui.painter()
            .circle_filled(avatar.center(), SPACE_16, palette.hover);
        draw_glyph_centered(ui.painter(), avatar, "L", FONT_BODY, palette.text);
        let has_text =
            !input.trim().is_empty() || !view.inline_comment_attachment.trim().is_empty();
        let mention_input = input.clone();
        let mut input = input;
        let icons = 1
            + usize::from(*show_discussion)
            + usize::from(*show_cancel)
            + usize::from(*show_attachment)
            + usize::from(*show_mentions);
        let icons_width = icons as f32 * SPACE_32 + SPACE_8;
        let width = (ui.available_width() - icons_width - SPACE_12).max(120.0);
        if ui
            .add(
                egui::TextEdit::multiline(&mut input)
                    .desired_rows(1)
                    .desired_width(width)
                    .hint_text(*hint)
                    .text_color(palette.text)
                    .frame(egui::Frame::NONE),
            )
            .changed()
        {
            commands.push(set_input(input));
        }
        ui.allocate_ui_with_layout(
            Vec2::new(icons_width, SPACE_32),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.add_space(SPACE_8);
                if send_button(ui, SPACE_32, palette, has_text)
                    .on_hover_text("Send")
                    .clicked()
                {
                    commands.push(send.clone());
                }
                if *show_cancel
                    && icon_button(ui, SPACE_32, palette, draw_close)
                        .on_hover_text("Cancel")
                        .clicked()
                {
                    commands.push(Command::ClosePageComment);
                }
                if *show_discussion
                    && icon_button(ui, SPACE_32, palette, draw_comment)
                        .on_hover_text(i18n::t("open_discussion"))
                        .clicked()
                {
                    commands.push(Command::OpenDiscussion(page_id.to_string()));
                }
                if *show_mentions {
                    let mention = icon_button(ui, SPACE_32, palette, draw_mention)
                        .on_hover_text(i18n::t("mention_hint"));
                    egui::Popup::menu(&mention).show(|ui| {
                        render_mention_menu(
                            ui,
                            view,
                            pages,
                            &mention_input,
                            set_input,
                            palette,
                            commands,
                            page_id,
                        );
                    });
                }
                if *show_attachment
                    && icon_button(ui, SPACE_32, palette, draw_attachment)
                        .on_hover_text("Attach a file")
                        .clicked()
                {
                    commands.push(Command::PickCommentAttachment);
                }
            },
        );
    });
    if *show_attachment && !view.inline_comment_attachment.trim().is_empty() {
        let name = std::path::Path::new(&view.inline_comment_attachment)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&view.inline_comment_attachment)
            .to_string();
        ui.horizontal(|ui| {
            ui.add_space(SPACE_32 + SPACE_12);
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(SPACE_16), Sense::hover());
            draw_attachment(ui.painter(), icon_rect, palette.muted);
            ui.label(
                egui::RichText::new(name)
                    .size(FONT_CAPTION)
                    .color(palette.text),
            );
            if icon_button(ui, SPACE_18, palette, draw_close)
                .on_hover_text("Remove attachment")
                .clicked()
            {
                commands.push(Command::SetInlineCommentAttachment(String::new()));
            }
        });
    }
    if let Some(status) = status {
        ui.add_space(SPACE_4);
        ui.horizontal(|ui| {
            ui.add_space(SPACE_32 + SPACE_12);
            ui.label(
                egui::RichText::new(*status)
                    .size(FONT_CAPTION)
                    .color(palette.muted),
            );
        });
    }
    ui.add_space(SPACE_4);
    ui.separator();
    ui.add_space(SPACE_8);
}

#[allow(clippy::too_many_arguments)]
fn render_mention_menu(
    ui: &mut egui::Ui,
    view: &ViewState,
    pages: &[(String, String)],
    input: &str,
    set_input: fn(String) -> Command,
    palette: &Palette,
    commands: &mut Vec<Command>,
    page_id: &str,
) {
    ui.set_width(300.0);
    ui.label(
        egui::RichText::new("Link to page")
            .size(FONT_CAPTION)
            .color(palette.muted),
    );
    let query_id = egui::Id::unique(("comment_mention_query", page_id));
    let mut query = ui
        .ctx()
        .data(|data| data.get_temp::<String>(query_id).unwrap_or_default());
    if ui
        .add(
            egui::TextEdit::singleline(&mut query)
                .hint_text(i18n::t("search"))
                .desired_width(ui.available_width()),
        )
        .changed()
    {
        ui.ctx()
            .data_mut(|data| data.insert_temp(query_id, query.clone()));
    }
    let needle = query.trim().to_lowercase();
    let matches = |name: &str| needle.is_empty() || name.to_lowercase().contains(&needle);
    ui.separator();
    for member in view
        .sharing
        .members
        .iter()
        .filter(|member| matches(&member.name))
        .take(6)
    {
        if ui.button(&member.name).clicked() {
            commands.push(set_input(format!("{input} @{} ", member.name)));
            ui.close();
        }
    }
    for (_, title) in pages.iter().filter(|(_, title)| matches(title)).take(8) {
        if ui.button(title).clicked() {
            commands.push(set_input(format!("{input} @{} ", title)));
            ui.close();
        }
    }
    ui.separator();
    if ui.button(i18n::t("today")).clicked() {
        let today = chrono::Local::now().format("%Y-%m-%d");
        commands.push(set_input(format!("{input} @{today} ")));
        ui.close();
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
            .rect_filled(rect, CornerRadius::same(4), palette.hover);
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

#[allow(clippy::too_many_arguments)]
fn render_block_comments_popup(
    ctx: &egui::Context,
    block_id: &str,
    anchor: Rect,
    threads: &[crate::ui::comments::InlineThreadView],
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    mention_pages: &[(String, String)],
) {
    let screen = ctx.viewport_rect();
    let pos = Pos2::new(
        (anchor.right() + SPACE_8)
            .min(screen.right() - 400.0)
            .max(screen.left() + SPACE_8),
        anchor.top().clamp(
            screen.top() + SPACE_8,
            (screen.bottom() - 240.0).max(screen.top() + SPACE_8),
        ),
    );
    let block_threads: Vec<&crate::ui::comments::InlineThreadView> = threads
        .iter()
        .filter(|thread| thread.block_ids.iter().any(|id| id == block_id))
        .collect();
    let count: usize = block_threads
        .iter()
        .map(|thread| thread.comments.len())
        .sum();
    egui::Area::new(egui::Id::unique(("block_comments", block_id)))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(palette.content)
                .corner_radius(CornerRadius::same(POPOVER_RADIUS))
                .stroke(Stroke::new(STROKE_HAIRLINE, palette.border))
                .inner_margin(egui::Margin::same(SPACE_8 as i8))
                .show(ui, |ui| {
                    ui.set_width(360.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} ({count})", i18n::t("comments")))
                                .strong()
                                .size(FONT_BODY)
                                .color(palette.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(ui, SPACE_18, palette, draw_close).clicked() {
                                commands.push(Command::CloseBlockComments);
                            }
                        });
                    });
                    if block_threads.is_empty() {
                        ui.label(
                            egui::RichText::new(i18n::t("no_comments"))
                                .size(FONT_MICRO)
                                .color(palette.muted),
                        );
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .show(ui, |ui| {
                                for thread in &block_threads {
                                    render_thread_quote(ui, &thread.excerpt, palette);
                                    render_comment_rows(
                                        ui,
                                        &thread.comments,
                                        view,
                                        palette,
                                        commands,
                                    );
                                }
                            });
                    }
                    ui.separator();
                    render_comment_composer(
                        ui,
                        view,
                        view.inline_comment_input.clone(),
                        Command::SetInlineCommentInput,
                        palette,
                        commands,
                        &CommentComposer {
                            hint: &i18n::t("add_comment"),
                            send: Command::AddInlineComment,
                            page_id: "",
                            show_discussion: false,
                            show_cancel: false,
                            show_attachment: true,
                            show_mentions: true,
                            pages: mention_pages,
                            status: view.inline_comment_status.as_deref(),
                        },
                    );
                });
        });
}

fn render_thread_quote(ui: &mut egui::Ui, excerpt: &str, palette: &Palette) {
    let lines = excerpt.lines().count().max(1);
    let height = lines as f32 * SPACE_18;
    ui.horizontal_top(|ui| {
        let (bar, _) = ui.allocate_exact_size(Vec2::new(2.0, height), Sense::hover());
        ui.painter()
            .rect_filled(bar, CornerRadius::ZERO, palette.accent);
        ui.add_space(SPACE_8);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = SPACE_2;
            for line in excerpt.lines() {
                ui.label(
                    egui::RichText::new(line)
                        .size(FONT_BODY)
                        .color(palette.text),
                );
            }
        });
    });
    ui.add_space(SPACE_6);
}

fn render_reaction_chip(
    ui: &mut egui::Ui,
    emoji: &str,
    count: usize,
    mine: bool,
    palette: &Palette,
) -> egui::Response {
    let count_text = count.to_string();
    let color = if mine { Color32::WHITE } else { palette.text };
    let galley = ui.painter().layout_no_wrap(
        count_text.clone(),
        FontId::proportional(FONT_CAPTION),
        color,
    );
    let width = SPACE_8 + SPACE_20 + SPACE_8 + galley.size().x + SPACE_8;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, SPACE_28), Sense::click());
    let fill = if mine { palette.accent } else { palette.hover };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(SPACE_14 as u8), fill);
    let emoji_rect = Rect::from_center_size(
        Pos2::new(rect.left() + SPACE_8 + SPACE_10, rect.center().y),
        Vec2::splat(SPACE_20),
    );
    draw_glyph_centered(ui.painter(), emoji_rect, emoji, SPACE_20, color);
    ui.painter().text(
        Pos2::new(rect.right() - SPACE_8, rect.center().y),
        Align2::RIGHT_CENTER,
        count_text,
        FontId::proportional(FONT_CAPTION),
        color,
    );
    response
}

fn render_comment_row(
    ui: &mut egui::Ui,
    comment: &InlineCommentView,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> bool {
    let indented = comment.reply_to.is_some();
    let margin = egui::Margin {
        left: if indented { SPACE_32 as i8 } else { 0 },
        right: 0,
        top: SPACE_10 as i8,
        bottom: SPACE_10 as i8,
    };
    let response = egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_12;
            let (avatar, _) = ui.allocate_exact_size(Vec2::splat(SPACE_32), Sense::hover());
            ui.painter()
                .circle_filled(avatar.center(), SPACE_16, palette.hover);
            let initial = comment
                .author
                .chars()
                .next()
                .map(|ch| ch.to_uppercase().to_string())
                .unwrap_or_else(|| "?".to_string());
            draw_glyph_centered(ui.painter(), avatar, &initial, FONT_BODY, palette.text);
            ui.vertical(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), SPACE_32),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_8;
                        ui.label(
                            egui::RichText::new(&comment.author)
                                .strong()
                                .size(FONT_BODY)
                                .color(palette.text),
                        );
                        ui.label(
                            egui::RichText::new(format_timestamp(
                                &comment.created_at,
                                view.settings.time_format,
                            ))
                            .size(FONT_CAPTION)
                            .color(palette.muted),
                        );
                        if comment.resolved {
                            ui.label(
                                egui::RichText::new(i18n::t("resolved"))
                                    .size(FONT_MICRO)
                                    .color(palette.accent),
                            );
                        }
                        if !comment.read {
                            ui.label(
                                egui::RichText::new("•")
                                    .size(FONT_MICRO)
                                    .color(palette.accent),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let more = icon_button(ui, SPACE_28, palette, draw_ellipsis)
                                .on_hover_text("More options");
                            egui::Popup::menu(&more).show(|ui| {
                                let resolve = if comment.resolved {
                                    i18n::t("unresolve")
                                } else {
                                    i18n::t("resolve")
                                };
                                if ui.button(resolve).clicked() {
                                    commands
                                        .push(Command::ToggleCommentResolved(comment.id.clone()));
                                    ui.close();
                                }
                                let read = if comment.read {
                                    i18n::t("mark_unread")
                                } else {
                                    i18n::t("mark_read")
                                };
                                if ui.button(read).clicked() {
                                    commands.push(Command::ToggleCommentRead(comment.id.clone()));
                                    ui.close();
                                }
                                if ui.button(i18n::t("edit")).clicked() {
                                    commands.push(Command::BeginEditComment(comment.id.clone()));
                                    ui.close();
                                }
                                if ui.button(i18n::t("copy_link")).clicked() {
                                    commands.push(Command::CopyCommentLink(comment.id.clone()));
                                    ui.close();
                                }
                                let mute = if comment.muted {
                                    i18n::t("unmute_replies")
                                } else {
                                    i18n::t("mute_replies")
                                };
                                if ui.button(mute).clicked() {
                                    commands.push(Command::ToggleCommentMuted(comment.id.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button(i18n::t("delete")).clicked() {
                                    if comment.block_level {
                                        commands
                                            .push(Command::DeleteInlineComment(comment.id.clone()));
                                    } else {
                                        commands
                                            .push(Command::DeletePageComment(comment.id.clone()));
                                    }
                                    ui.close();
                                }
                            });
                            let react = icon_button(ui, SPACE_28, palette, draw_emoji)
                                .on_hover_text("Add a reaction");
                            egui::Popup::menu(&react).show(|ui| {
                                ui.set_width(320.0);
                                let query_id =
                                    egui::Id::unique(("comment_reaction_query", &comment.id));
                                let category_id =
                                    egui::Id::unique(("comment_reaction_category", &comment.id));
                                let mut query = ui.ctx().data(|data| {
                                    data.get_temp::<String>(query_id).unwrap_or_default()
                                });
                                let category = ui
                                    .ctx()
                                    .data(|data| data.get_temp::<EmojiCategory>(category_id))
                                    .unwrap_or(EmojiCategory::People);
                                let out = picker_content(
                                    ui,
                                    &mut query,
                                    None,
                                    &[],
                                    &[],
                                    category,
                                    220.0,
                                    palette,
                                    false,
                                );
                                if out.query_changed {
                                    ui.ctx()
                                        .data_mut(|data| data.insert_temp(query_id, query.clone()));
                                }
                                if out.category != category {
                                    ui.ctx().data_mut(|data| {
                                        data.insert_temp(category_id, out.category);
                                    });
                                }
                                if let Some(emoji) = out.picked {
                                    commands.push(Command::ToggleCommentReaction {
                                        id: comment.id.clone(),
                                        emoji,
                                    });
                                    ui.close();
                                }
                            });
                        });
                    },
                );
                if view
                    .editing_comment
                    .as_ref()
                    .is_some_and(|(id, _)| id == &comment.id)
                {
                    let mut draft = view
                        .editing_comment
                        .as_ref()
                        .map(|(_, text)| text.clone())
                        .unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut draft)
                                .desired_width(ui.available_width())
                                .desired_rows(2)
                                .text_color(palette.text),
                        )
                        .changed()
                    {
                        commands.push(Command::SetEditCommentInput(draft));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(i18n::t("cancel")).clicked() {
                            commands.push(Command::CancelCommentEdit);
                        }
                        if ui.button(i18n::t("save")).clicked() {
                            commands.push(Command::SaveCommentEdit);
                        }
                    });
                } else {
                    ui.add_space(SPACE_2);
                    ui.label(
                        egui::RichText::new(&comment.text)
                            .size(FONT_BODY)
                            .color(palette.text),
                    );
                }
                if !comment.attachments.is_empty() {
                    ui.add_space(SPACE_4);
                    for path in &comment.attachments {
                        let name = std::path::Path::new(path)
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or(path);
                        ui.horizontal(|ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(SPACE_16), Sense::hover());
                            draw_attachment(ui.painter(), icon_rect, palette.muted);
                            ui.label(
                                egui::RichText::new(name)
                                    .size(FONT_CAPTION)
                                    .color(palette.text),
                            );
                        });
                    }
                }
                if !comment.reactions.is_empty() {
                    ui.add_space(SPACE_6);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_6;
                        let mut seen: Vec<&str> = Vec::new();
                        for reaction in &comment.reactions {
                            if seen.iter().any(|emoji| *emoji == reaction.emoji) {
                                continue;
                            }
                            seen.push(&reaction.emoji);
                            let count = comment
                                .reactions
                                .iter()
                                .filter(|other| other.emoji == reaction.emoji)
                                .count();
                            let mine = comment.reactions.iter().any(|other| {
                                other.emoji == reaction.emoji
                                    && other.created_by.as_deref() == Some("Local user")
                            });
                            let chip =
                                render_reaction_chip(ui, &reaction.emoji, count, mine, palette);
                            let chip = if mine {
                                chip.on_hover_text("Remove your reaction")
                            } else {
                                chip.on_hover_text("Add reaction")
                            };
                            if chip.clicked() {
                                commands.push(Command::ToggleCommentReaction {
                                    id: comment.id.clone(),
                                    emoji: reaction.emoji.clone(),
                                });
                            }
                        }
                    });
                }
                if !comment.block_level {
                    ui.add_space(SPACE_4);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(i18n::t("reply_action"))
                                        .size(FONT_CAPTION)
                                        .color(palette.muted),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Reply")
                            .clicked()
                        {
                            commands.push(Command::BeginReply(comment.id.clone()));
                        }
                    });
                }
            });
        });
    });
    ui.interact(
        response.response.rect,
        egui::Id::unique(("comment_hover", &comment.id)),
        Sense::hover(),
    )
    .hovered()
}

fn render_comment_rows(
    ui: &mut egui::Ui,
    comments: &[InlineCommentView],
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let mut hovered: Option<String> = None;
    for comment in ordered_comments(comments) {
        let row_hovered = ui
            .push_id(&comment.id, |ui| {
                render_comment_row(ui, &comment, view, palette, commands)
            })
            .inner;
        if row_hovered {
            hovered = Some(comment.id.clone());
        }
        if comment.reply_to.is_none() {
            ui.separator();
        } else {
            ui.add_space(SPACE_4);
        }
    }
    let owns_hover = view
        .hovered_comment
        .as_ref()
        .is_some_and(|id| comments.iter().any(|comment| &comment.id == id));
    if hovered != view.hovered_comment && (hovered.is_some() || owns_hover) {
        commands.push(Command::HoverComment(hovered));
    }
}

/// The right-side discussion surface opened from a page comment.
pub(crate) fn render_discussion(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    page_id: &str,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let Some(page) = ws.page(page_id) else {
        return;
    };
    let mention_pages: Vec<(String, String)> = ws
        .pages
        .iter()
        .map(|page| (page.id.clone(), page.title.clone()))
        .collect();
    ui.add_space(SPACE_8);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(i18n::t("discussion"))
                .font(strong_font(FONT_SUBTITLE))
                .color(palette.text),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, SPACE_18, palette, draw_close).clicked() {
                commands.push(Command::CloseDiscussion);
            }
        });
    });
    ui.separator();
    // The list scrolls, but the reply composer stays pinned above the bottom
    // edge so a discussion can always be answered in the side peek (spec-173).
    let list_height = (ui.available_height() - 220.0).max(120.0);
    egui::ScrollArea::vertical()
        .max_height(list_height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let comments = page_comment_views(page);
            render_comment_rows(ui, &comments, view, palette, commands);
        });
    ui.separator();
    render_comment_composer(
        ui,
        view,
        view.comment_input.clone(),
        Command::SetCommentInput,
        palette,
        commands,
        &CommentComposer {
            hint: &i18n::t("reply"),
            send: Command::AddPageComment,
            page_id,
            show_discussion: false,
            show_cancel: false,
            show_attachment: true,
            show_mentions: true,
            pages: &mention_pages,
            status: None,
        },
    );
}

// ---- Page -----------------------------------------------------------------

/// One subpage row inside a `ChildPage` marker run.
fn render_subpage_row(
    ui: &mut egui::Ui,
    subpages: &HashMap<String, (String, String)>,
    block: &Block,
    width: f32,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> bool {
    let Some((title, icon)) = subpages.get(&block.text) else {
        return false;
    };
    let indent = 2.0 * BLOCK_CONTROL_WIDTH + BLOCK_CONTROL_GAP;
    let width = width - indent;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, BLOCK_ROW_HEIGHT), Sense::click());
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(4), palette.hover);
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
    });
    true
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
                .rect_filled(rect, CornerRadius::same(4), palette.hover);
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
    let cursors_by_block = super::cursors::index_cursors(&view.remote_cursors, &view.current_page);
    let inline_threads = crate::ui::comments::inline_threads(ws, &view.current_page);
    let recent_pages: Vec<(String, String, String)> = ws
        .pages
        .iter()
        .take(8)
        .map(|page| (page.id.clone(), page.title.clone(), page.icon.clone()))
        .collect();
    let mention_pages: Vec<(String, String)> = ws
        .pages
        .iter()
        .map(|page| (page.id.clone(), page.title.clone()))
        .collect();
    let comment_counts = crate::ui::comments::comment_counts(ws, &view.current_page);
    let comment_marks = crate::ui::comments::comment_marks_by_block(ws, &view.current_page);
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

    if view.discussion_page.is_none() && (view.page_comment_open || !page.comments.is_empty()) {
        ui.horizontal(|ui| {
            ui.add_space(gutter);
            ui.vertical(|ui| {
                ui.set_width(width);
                let comments = page_comment_views(page);
                render_comment_rows(ui, &comments, view, palette, commands);
                render_comment_composer(
                    ui,
                    view,
                    view.comment_input.clone(),
                    Command::SetCommentInput,
                    palette,
                    commands,
                    &CommentComposer {
                        hint: &i18n::t("add_comment"),
                        send: Command::AddPageComment,
                        page_id: &page.id,
                        show_discussion: true,
                        show_cancel: true,
                        show_attachment: true,
                        show_mentions: true,
                        pages: &mention_pages,
                        status: None,
                    },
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
    let interactive = view.block_selecting || view.drag_from.is_some();
    let selection: HashSet<&str> = view.page_selection.iter().map(String::as_str).collect();
    let mut selection_rect: Option<Rect> = None;
    let mut text_selection: Option<TextSelection> = None;
    let mut index = HeightIndex::sync(ui.ctx(), &page.id, &page.blocks);

    if !interactive
        && view.focus_block.is_none()
        && view.slash_for.is_none()
        && selection.is_empty()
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
                render_subpage_row(ui, &subpages, block, width, palette, commands);
                if cursor + 1 == block_count {
                    render_add_subpage_row(ui, width, &current_page_id, palette, commands);
                }
                let content_height = (ui.cursor().top() - before).max(0.0);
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
                render_subpage_row(ui, &subpages, block, width, palette, commands);
                if cursor + 1 == block_count {
                    render_add_subpage_row(ui, width, &current_page_id, palette, commands);
                }
                let content_height = (ui.cursor().top() - before).max(0.0);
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
            &inline_threads,
            view,
            palette,
            commands,
            &mention_pages,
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
    let anchor = if view.inline_selection.is_some()
        || view.block_toolbar_panel.is_some()
        || text_selection.is_some()
    {
        ui.ctx()
            .data(|data| data.get_temp(egui::Id::unique("block_text_anchor")))
    } else {
        None
    }
    .or(selection_rect)
    .or_else(|| text_selection.as_ref().map(|text| text.rect));
    let toolbar_rect = if let Some(anchor) = anchor
        && !view.lock_page
    {
        render_block_toolbar(
            ui.ctx(),
            anchor,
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
