//! Comment and discussion surfaces: composer, rows, block popup and side peek.
//!
//! All three comment surfaces share the same composer, row renderer and
//! header so they cannot drift apart. The data comes from the cached
//! `PageCommentProjection` (spec-182).

use crate::i18n;
use crate::model::Workspace;
use egui::{CornerRadius, Pos2, Rect, Sense, Vec2};

use super::super::super::commands::Command;
use super::super::super::emoji_categories::EmojiCategory;
use super::super::super::emoji_picker::picker_content;
use super::super::super::icons::{
    draw_attachment, draw_close, draw_comment, draw_ellipsis, draw_emoji, draw_mention,
    icon_button, send_button,
};
use super::super::super::palette::Palette;
use super::super::super::view::ViewState;
use super::super::super::widgets::{SurfaceKind, panel_header, reaction_chip, surface_frame};
use crate::ui::comments::{InlineCommentView, ordered_comments};
use crate::ui::constants::{
    COMMENT_COMPOSER_MIN_WIDTH, COMMENT_MENTION_MENU_WIDTH, COMMENT_POPOVER_MAX_HEIGHT,
    COMMENT_POPOVER_SCREEN_RESERVE_X, COMMENT_POPOVER_SCREEN_RESERVE_Y, COMMENT_POPOVER_WIDTH,
    COMMENT_REACTION_GRID_HEIGHT, COMMENT_REACTION_MENU_WIDTH, DISCUSSION_LIST_MIN_HEIGHT,
    DISCUSSION_LIST_RESERVE, FONT_BODY, FONT_CAPTION, FONT_MICRO, SPACE_2, SPACE_4, SPACE_6,
    SPACE_8, SPACE_10, SPACE_12, SPACE_16, SPACE_18, SPACE_28, SPACE_32,
};
// ---- Comments --------------------------------------------------------------

/// Per-surface composer context: what to send, where, and which links to show.
/// Replacing three booleans and an empty-string sentinel with one typed value
/// makes invalid combinations unrepresentable (spec-182).
pub(super) enum CommentComposerContext<'a> {
    /// The page's own conversation shown below the title.
    PageBody { page_id: &'a str },
    /// The right-side discussion panel for one page.
    Discussion { page_id: &'a str },
    /// The anchored block-comment popup.
    BlockThread,
}

impl CommentComposerContext<'_> {
    fn page_id(&self) -> &str {
        match self {
            Self::PageBody { page_id } | Self::Discussion { page_id } => page_id,
            Self::BlockThread => "",
        }
    }

    fn hint(&self) -> String {
        match self {
            Self::PageBody { .. } | Self::BlockThread => i18n::t("add_comment"),
            Self::Discussion { .. } => i18n::t("reply"),
        }
    }

    fn send(&self) -> Command {
        match self {
            Self::PageBody { .. } | Self::Discussion { .. } => Command::AddPageComment,
            Self::BlockThread => Command::AddInlineComment,
        }
    }

    fn shows_discussion(&self) -> bool {
        matches!(self, Self::PageBody { .. })
    }

    fn status<'a>(&self, view: &'a ViewState) -> Option<&'a str> {
        match self {
            Self::BlockThread => view.inline_comment_status.as_deref(),
            Self::PageBody { .. } | Self::Discussion { .. } => None,
        }
    }
}

pub(super) fn render_comment_composer(
    ui: &mut egui::Ui,
    view: &ViewState,
    input: String,
    set_input: fn(String) -> Command,
    palette: &Palette,
    commands: &mut Vec<Command>,
    context: &CommentComposerContext<'_>,
) {
    let page_id = context.page_id();
    let send = context.send();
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
        let _ = super::super::super::widgets::avatar(ui, "L", "L", SPACE_32, palette);
        let mention_input = input.clone();
        let mut input = input;
        let icons = 1
            + usize::from(context.shows_discussion())
            + 1 // attachment
            + 1; // mentions
        let icons_width = icons as f32 * SPACE_32 + SPACE_8;
        let width = (ui.available_width() - icons_width - SPACE_12).max(COMMENT_COMPOSER_MIN_WIDTH);
        let newline = if view.settings.device.enter_new_line {
            egui::Modifiers::NONE
        } else {
            egui::Modifiers::SHIFT
        };
        let edit = ui.add(
            egui::TextEdit::multiline(&mut input)
                .return_key(egui::KeyboardShortcut::new(newline, egui::Key::Enter))
                .desired_rows(1)
                .desired_width(width)
                .hint_text(context.hint())
                .text_color(palette.text)
                .frame(egui::Frame::NONE),
        );
        let has_text =
            !input.trim().is_empty() || !view.inline_comment_attachment.trim().is_empty();
        if edit.changed() {
            commands.push(set_input(input));
        }
        let send_with_key = edit.has_focus()
            && ui.input_mut(|input| {
                input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
                    || (!view.settings.device.enter_new_line
                        && input.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
            });
        if send_with_key && has_text {
            commands.push(send.clone());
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
                if context.shows_discussion()
                    && icon_button(ui, SPACE_32, palette, draw_comment)
                        .on_hover_text(i18n::t("open_discussion"))
                        .clicked()
                {
                    commands.push(Command::OpenDiscussion(page_id.to_string()));
                }
                {
                    let mention = icon_button(ui, SPACE_32, palette, draw_mention)
                        .on_hover_text(i18n::t("mention_hint"));
                    egui::Popup::menu(&mention)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            render_mention_menu(
                                ui,
                                view,
                                &view.comments.mention_pages,
                                &mention_input,
                                set_input,
                                palette,
                                commands,
                                page_id,
                            );
                        });
                }
                if icon_button(ui, SPACE_32, palette, draw_attachment)
                    .on_hover_text("Attach a file")
                    .clicked()
                {
                    commands.push(Command::PickCommentAttachment);
                }
            },
        );
    });
    if !view.inline_comment_attachment.trim().is_empty() {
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
    if let Some(status) = context.status(view) {
        ui.add_space(SPACE_4);
        ui.horizontal(|ui| {
            ui.add_space(SPACE_32 + SPACE_12);
            ui.label(
                egui::RichText::new(status)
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
    ui.set_width(COMMENT_MENTION_MENU_WIDTH);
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
        let today = jiff::Timestamp::now()
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .date();
        commands.push(set_input(format!("{input} @{today} ")));
        ui.close();
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_block_comments_popup(
    ctx: &egui::Context,
    block_id: &str,
    anchor: Rect,
    projection: &crate::ui::comments::PageCommentProjection,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    focus: Option<&str>,
) {
    let screen = ctx.viewport_rect();
    let pos = Pos2::new(
        (anchor.right() + SPACE_8)
            .min(screen.right() - COMMENT_POPOVER_SCREEN_RESERVE_X)
            .max(screen.left() + SPACE_8),
        anchor.top().clamp(
            screen.top() + SPACE_8,
            (screen.bottom() - COMMENT_POPOVER_SCREEN_RESERVE_Y).max(screen.top() + SPACE_8),
        ),
    );
    let block_threads: Vec<&crate::ui::comments::InlineThreadView> = projection
        .threads_for_block(block_id)
        .into_iter()
        .filter(|thread| {
            focus.is_none_or(|comment_id| {
                thread
                    .comments
                    .iter()
                    .any(|comment| comment.id == comment_id)
            })
        })
        .collect();
    let count: usize = block_threads
        .iter()
        .map(|thread| thread.comments.len())
        .sum();
    egui::Area::new(egui::Id::unique(("block_comments", block_id)))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            surface_frame(palette, SurfaceKind::Popover).show(ui, |ui| {
                ui.set_width(COMMENT_POPOVER_WIDTH);
                if panel_header(ui, &i18n::t("comments"), Some(count), palette) {
                    commands.push(Command::CloseBlockComments);
                }
                if block_threads.is_empty() {
                    ui.label(
                        egui::RichText::new(i18n::t("no_comments"))
                            .size(FONT_MICRO)
                            .color(palette.muted),
                    );
                } else {
                    crate::ui::autoscroll::ScrollArea::vertical()
                        .max_height(COMMENT_POPOVER_MAX_HEIGHT)
                        .show(ui, |ui| {
                            for thread in &block_threads {
                                render_thread_quote(ui, &thread.excerpt, palette);
                                render_comment_rows(ui, &thread.comments, view, palette, commands);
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
                    &CommentComposerContext::BlockThread,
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

fn render_comment_row(
    ui: &mut egui::Ui,
    comment: &InlineCommentView,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let indented = comment.reply_to.is_some();
    let margin = egui::Margin {
        left: if indented { SPACE_32 as i8 } else { 0 },
        right: 0,
        top: SPACE_10 as i8,
        bottom: SPACE_10 as i8,
    };
    egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_12;
            let _ =
                super::super::super::widgets::avatar(ui, &comment.author, "?", SPACE_32, palette);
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
                            egui::RichText::new(view.settings.timestamp(&comment.created_at))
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
                                ui.set_width(COMMENT_REACTION_MENU_WIDTH);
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
                                    COMMENT_REACTION_GRID_HEIGHT,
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
                        if super::super::super::widgets::secondary_button(
                            ui,
                            &i18n::t("cancel"),
                            palette,
                        )
                        .clicked()
                        {
                            commands.push(Command::CancelCommentEdit);
                        }
                        if ui
                            .add(super::super::super::widgets::primary_button_auto(
                                &i18n::t("save"),
                                palette,
                            ))
                            .clicked()
                        {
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
                if !comment.reaction_chips.is_empty() {
                    ui.add_space(SPACE_6);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_6;
                        for summary in &comment.reaction_chips {
                            let chip = reaction_chip(
                                ui,
                                &summary.emoji,
                                summary.count,
                                summary.mine,
                                palette,
                            );
                            let chip = if summary.mine {
                                chip.on_hover_text("Remove your reaction")
                            } else {
                                chip.on_hover_text("Add reaction")
                            };
                            if chip.clicked() {
                                commands.push(Command::ToggleCommentReaction {
                                    id: comment.id.clone(),
                                    emoji: summary.emoji.clone(),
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
}

pub(super) fn render_comment_rows(
    ui: &mut egui::Ui,
    comments: &[InlineCommentView],
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    for comment in ordered_comments(comments) {
        ui.push_id(&comment.id, |ui| {
            render_comment_row(ui, &comment, view, palette, commands);
        });
        if comment.reply_to.is_none() {
            ui.separator();
        } else {
            ui.add_space(SPACE_4);
        }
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
    if ws.page(page_id).is_none() {
        return;
    }
    ui.add_space(SPACE_8);
    if panel_header(ui, &i18n::t("discussion"), None, palette) {
        commands.push(Command::CloseDiscussion);
    }
    ui.separator();
    // The list scrolls, but the reply composer stays pinned above the bottom
    // edge so a discussion can always be answered in the side peek (spec-173).
    let list_height =
        (ui.available_height() - DISCUSSION_LIST_RESERVE).max(DISCUSSION_LIST_MIN_HEIGHT);
    crate::ui::autoscroll::ScrollArea::vertical()
        .max_height(list_height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            render_comment_rows(ui, &view.comments.page_rows, view, palette, commands);
        });
    ui.separator();
    render_comment_composer(
        ui,
        view,
        view.comment_input.clone(),
        Command::SetCommentInput,
        palette,
        commands,
        &CommentComposerContext::Discussion { page_id },
    );
}
