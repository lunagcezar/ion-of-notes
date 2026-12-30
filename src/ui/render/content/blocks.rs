//! Editable block rendering and block-level shortcuts.

use crate::model::{Block, BlockKind};
use crate::server::realtime::Awareness;
use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Stroke, Vec2};

use crate::i18n;
use crate::ui::comments::CommentMark;
use crate::ui::constants::{
    BLOCK_BODY_SIZE, BLOCK_BULLET_SIZE, BLOCK_CALLOUT_PADDING, BLOCK_CODE_PADDING,
    BLOCK_CONTROL_GAP, BLOCK_CONTROL_HEIGHT, BLOCK_CONTROL_WIDTH, BLOCK_DIVIDER_HEIGHT,
    BLOCK_DRAG_OVER, BLOCK_MONO_SIZE, BLOCK_ROW_HEIGHT, BLOCK_SMALL_SIZE, BLOCK_TODO_SIZE,
    DRAG_GHOST_MAX_WIDTH, DRAG_GHOST_MIN_WIDTH, FONT_CAPTION, FONT_ROW, ROW_RADIUS, SPACE_4,
    SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_16, SPACE_18, SPACE_20, SPACE_22,
    SPACE_26, SPACE_40, SPACE_60, SPACE_70, STROKE_EMPHASIS, STROKE_HAIRLINE,
};

use super::super::super::block_selection::{
    BlockFormat, InlineAction, SelectAllStage, inline_action, reaction_counts, rich_runs,
    select_all_stage,
};
use super::super::super::commands::{BlockToolbarPanel, Command};
use super::super::super::icons::{
    draw_bullet_dot, draw_check_box, draw_dots, draw_glyph_centered, draw_note, draw_page,
    draw_plus, icon_button,
};
use super::super::super::palette::{Palette, strong_font, text_color};
use super::ContentView;
use super::cursors::draw_remote_cursors;
use super::page::body_font;
use std::collections::HashMap;

/// A non-empty text selection inside one block (spec-157).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TextSelection {
    pub block: String,
    pub start: usize,
    pub end: usize,
    pub rect: Rect,
}

/// What one rendered block contributes to the selection toolbar.
#[derive(Debug, Clone, Default)]
pub(super) struct BlockSelectionState {
    pub layout: Option<super::selection::SelectionLayout>,
    /// The inline text selection when this block is focused.
    pub text: Option<TextSelection>,
    pub drag_origin: Option<usize>,
}

fn backspace_on_empty(ui: &egui::Ui, response: &egui::Response, text: &str) -> bool {
    response.has_focus() && text.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Backspace))
}

fn shortcut_modifiers(ctrl: bool, shift: bool, alt: bool) -> egui::Modifiers {
    egui::Modifiers {
        ctrl,
        shift,
        alt,
        ..Default::default()
    }
}

/// Apply one of the documented inline-editor shortcuts to the selected range.
/// Shift/Alt variants are checked before the plain Ctrl variants because
/// `consume_key` deliberately ignores extra modifiers.
fn apply_inline_shortcuts(
    ui: &egui::Ui,
    block: &str,
    start: usize,
    end: usize,
    commands: &mut Vec<Command>,
) {
    let combos = [
        (true, true, false, egui::Key::S, "s"),
        (true, true, false, egui::Key::X, "x"),
        (true, true, false, egui::Key::E, "e"),
        (true, true, false, egui::Key::H, "h"),
        (true, true, false, egui::Key::M, "m"),
        (true, false, true, egui::Key::Backslash, "\\"),
        (true, false, false, egui::Key::B, "b"),
        (true, false, false, egui::Key::I, "i"),
        (true, false, false, egui::Key::U, "u"),
        (true, false, false, egui::Key::E, "e"),
        (true, false, false, egui::Key::K, "k"),
    ];
    for (ctrl, shift, alt, key, name) in combos {
        let modifiers = shortcut_modifiers(ctrl, shift, alt);
        if !ui.input_mut(|input| input.consume_key(modifiers, key)) {
            continue;
        }
        let Some(action) = inline_action(ctrl, shift, alt, name) else {
            continue;
        };
        match action {
            InlineAction::Bold
            | InlineAction::Italic
            | InlineAction::Underline
            | InlineAction::Strikethrough
            | InlineAction::Code => {
                let format = match action {
                    InlineAction::Bold => BlockFormat::Bold,
                    InlineAction::Italic => BlockFormat::Italic,
                    InlineAction::Underline => BlockFormat::Underline,
                    InlineAction::Strikethrough => BlockFormat::Strikethrough,
                    InlineAction::Code => BlockFormat::Code,
                    _ => unreachable!(),
                };
                commands.push(Command::ToggleBlockTextFormat {
                    block: block.to_string(),
                    start,
                    end,
                    format,
                });
            }
            InlineAction::Equation => {
                commands.push(Command::MarkBlockTextEquation {
                    block: block.to_string(),
                    start,
                    end,
                });
            }
            InlineAction::ClearFormatting => {
                commands.push(Command::ClearBlockTextFormatting {
                    block: block.to_string(),
                    start,
                    end,
                });
            }
            InlineAction::ColorPicker
            | InlineAction::LinkPicker
            | InlineAction::CommentComposer => {
                let panel = match action {
                    InlineAction::ColorPicker => BlockToolbarPanel::Color,
                    InlineAction::LinkPicker => BlockToolbarPanel::Link,
                    InlineAction::CommentComposer => BlockToolbarPanel::Comment,
                    _ => unreachable!(),
                };
                commands.push(Command::SetInlineSelection {
                    block: block.to_string(),
                    start,
                    end,
                });
                commands.push(Command::ToggleBlockToolbarPanel(panel));
            }
        }
    }
}

/// Append a run, splitting it where comment markers start/end. Commented
/// characters get a soft yellow background and underline, like Notion; the
/// marker of the hovered comment becomes stronger (spec-176).
///
/// The previous implementation called a linear mark scan for every character
/// (`O(text × marks)`). This is a single interval sweep (`O(text + marks)`) and
/// it returns before building any character buffer when the block has no
/// marks (spec-182).
fn append_comment_ranges(
    job: &mut egui::text::LayoutJob,
    text: &str,
    format: &egui::TextFormat,
    run_start: usize,
    marks: &[CommentMark],
    hovered: Option<&str>,
) {
    if marks.is_empty() {
        if !text.is_empty() {
            job.append(text, 0.0, format.clone());
        }
        return;
    }
    let local_len = text.chars().count();
    if local_len == 0 {
        return;
    }
    let mut events: Vec<(usize, i32, bool)> = Vec::with_capacity(marks.len() * 2);
    for mark in marks {
        let start = mark.start.saturating_sub(run_start);
        let end = mark.end.saturating_sub(run_start).min(local_len);
        if start >= end || start >= local_len {
            continue;
        }
        let hot = hovered == Some(mark.comment_id.as_str());
        events.push((start, 1, hot));
        events.push((end, -1, hot));
    }
    if events.is_empty() {
        job.append(text, 0.0, format.clone());
        return;
    }
    // At one index, closing intervals first and opening ones after keeps the
    // half-open `[start, end)` state correct.
    events.sort_by_key(|(at, delta, _)| (*at, *delta));

    let mut active = 0i32;
    let mut hot = 0i32;
    let mut next = 0usize;
    let mut segment_start = 0usize;
    let mut state = (false, false);
    for (char_index, (byte, _)) in text.char_indices().enumerate() {
        while next < events.len() && events[next].0 == char_index {
            let (_, delta, is_hot) = events[next];
            if delta > 0 {
                active += 1;
                if is_hot {
                    hot += 1;
                }
            } else {
                active -= 1;
                if is_hot {
                    hot -= 1;
                }
            }
            next += 1;
        }
        let next_state = (active > 0, hot > 0);
        if char_index == 0 {
            state = next_state;
            continue;
        }
        if next_state != state {
            append_comment_segment(job, &text[segment_start..byte], state, format);
            segment_start = byte;
            state = next_state;
        }
    }
    append_comment_segment(job, &text[segment_start..], state, format);
}

fn append_comment_segment(
    job: &mut egui::text::LayoutJob,
    segment: &str,
    state: (bool, bool),
    format: &egui::TextFormat,
) {
    if segment.is_empty() {
        return;
    }
    let mut segment_format = format.clone();
    if state.0 {
        let alpha = if state.1 { 110 } else { 40 };
        segment_format.background = Color32::from_rgba_unmultiplied(255, 212, 0, alpha);
        let width = if state.1 { 2.0 } else { 1.0 };
        segment_format.underline = Stroke::new(width, Color32::from_rgb(222, 178, 32));
    }
    job.append(segment, 0.0, segment_format);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_block(
    ui: &mut egui::Ui,
    block: &mut Block,
    index: usize,
    numbered: &mut usize,
    width: f32,
    gutter: f32,
    view: &ContentView,
    remote_cursors: &HashMap<&str, Vec<&Awareness>>,
    palette: &Palette,
    commands: &mut Vec<Command>,
    block_count: usize,
    comment_count: usize,
    comment_marks: &[CommentMark],
) -> BlockSelectionState {
    let row_min = ui.available_rect_before_wrap().min;
    let row_rect = Rect::from_min_size(row_min, Vec2::new(width + gutter, BLOCK_ROW_HEIGHT));
    let is_selected = view.page_selection.iter().any(|id| id == &block.id);
    let action_selected = view.slash_actions && view.slash_for.as_deref() == Some(&block.id);
    let block_fill = block
        .colors
        .background
        .as_deref()
        .map(|name| text_color(name, palette.dark).gamma_multiply(0.21));
    let foreground = block
        .colors
        .foreground
        .as_deref()
        .map_or(palette.text, |name| text_color(name, palette.dark));
    let row_highlight =
        (action_selected || block_fill.is_some()).then(|| ui.painter().add(egui::Shape::Noop));
    let drag_origin = std::cell::Cell::new(None);
    let selection_layout = std::cell::RefCell::new(None);
    let dragging_text = view
        .block_text_selection
        .as_ref()
        .is_some_and(|selection| selection.dragging);
    let hover = ui
        .input(|i| i.pointer.hover_pos())
        .map(|p| row_rect.contains(p))
        .unwrap_or(false);
    let menu_pos = Pos2::new(row_rect.min.x + SPACE_60, row_rect.min.y);

    if view.slash_dismissed.as_deref() == Some(block.id.as_str()) && !block.text.starts_with('/') {
        commands.push(Command::ClearSlashDismissed);
    }

    // While the six-dot handle is being dragged, the nearest gap above or
    // below a block becomes the reorder target (spec-064).
    if view.drag_from.is_some()
        && let Some(p) = ui.ctx().pointer_interact_pos()
        && row_rect
            .expand2(Vec2::new(0.0, BLOCK_DRAG_OVER))
            .contains(p)
    {
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("block_drag_over"), true);
        });
        commands.push(Command::HoverBlockDrag {
            block: block.id.clone(),
            before: p.y < row_rect.center().y,
        });
    }
    if view.drag_to.as_deref() == Some(block.id.as_str())
        && view.drag_from.as_deref() != Some(block.id.as_str())
    {
        let y = if view.drag_before {
            row_rect.top()
        } else {
            row_rect.max.y
        };
        ui.painter().hline(
            row_rect.x_range(),
            y,
            Stroke::new(STROKE_EMPHASIS, palette.accent),
        );
    }

    let mut delete_empty = false;
    let text_selection: std::cell::RefCell<Option<TextSelection>> = std::cell::RefCell::new(None);
    let body = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        // Keep layout stable regardless of hover to avoid stealing TextEdit focus.
        let plus_rect = ui
            .allocate_exact_size(
                Vec2::new(BLOCK_CONTROL_WIDTH, BLOCK_CONTROL_HEIGHT),
                Sense::hover(),
            )
            .0;
        let handle_rect = ui
            .allocate_exact_size(
                Vec2::new(BLOCK_CONTROL_WIDTH, BLOCK_CONTROL_HEIGHT),
                Sense::hover(),
            )
            .0;
        ui.add_space(BLOCK_CONTROL_GAP);
        let locked = view.lock_page;
        let block_id_for_edit = block.id.clone();
        let page_id_for_edit = view.current_page.clone();
        let edit_id = egui::Id::unique(("block_edit", &block.id, index));
        let pending_commands = std::cell::RefCell::new(Vec::new());
        let open_actions = |pos| Command::OpenSlash {
            block: block_id_for_edit.clone(),
            pos,
            query: String::new(),
            actions: true,
        };
        if !locked && ui.memory(|memory| memory.has_focus(edit_id)) {
            // Notion-style split: Enter creates a new block; Shift+Enter keeps
            // the native newline behavior.
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                commands.push(Command::SplitBlock(block.id.clone()));
            }
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Slash)) {
                commands.push(open_actions(handle_rect.right_top()));
            }
        }
        if view.focus_block.as_deref() == Some(block.id.as_str()) {
            ui.memory_mut(|memory| memory.request_focus(edit_id));
            if view.focus_block_at_end {
                let mut state = egui::TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
                let end = block.text.chars().count();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(end),
                    )));
                egui::TextEdit::store_state(ui.ctx(), edit_id, state);
            }
            commands.push(Command::ClearBlockFocus);
        }
        let runs = rich_runs(block);
        let runs_joined: String = runs.iter().map(|run| run.text.as_str()).collect();
        let edit = |ui: &mut egui::Ui,
                    block: &mut Block,
                    font: FontId,
                    w: f32|
         -> egui::widgets::text_edit::TextEditOutput {
            let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, wrap_width: f32| {
                let mut job = egui::text::LayoutJob::default();
                if !runs.is_empty() && runs_joined == buffer.as_str() {
                    let mut run_start = 0usize;
                    for run in &runs {
                        let annotations = &run.annotations;
                        let mut format = egui::TextFormat {
                            font_id: font.clone(),
                            color: if annotations.color == "default" {
                                foreground
                            } else {
                                text_color(&annotations.color, palette.dark)
                            },
                            italics: annotations.italic,
                            underline: if annotations.underline || run.link.is_some() {
                                Stroke::new(
                                    STROKE_HAIRLINE,
                                    text_color(&annotations.color, palette.dark),
                                )
                            } else {
                                Stroke::NONE
                            },
                            strikethrough: if annotations.strikethrough {
                                Stroke::new(
                                    STROKE_HAIRLINE,
                                    text_color(&annotations.color, palette.dark),
                                )
                            } else {
                                Stroke::NONE
                            },
                            ..Default::default()
                        };
                        if run.link.is_some() && annotations.color == "default" {
                            format.color = palette.accent;
                        }
                        if annotations.bold {
                            format.font_id = strong_font(font.size);
                        }
                        if annotations.code {
                            format.font_id = FontId::monospace(font.size);
                            format.background = palette.code_bg;
                        }
                        if run.equation {
                            format.font_id = FontId::monospace(font.size);
                            format.italics = true;
                            if annotations.color == "default" {
                                format.color = text_color("purple", palette.dark);
                            }
                        }
                        append_comment_ranges(
                            &mut job,
                            &run.text,
                            &format,
                            run_start,
                            comment_marks,
                            view.hovered_comment.as_deref(),
                        );
                        run_start += run.text.chars().count();
                    }
                } else {
                    job.append(
                        buffer.as_str(),
                        0.0,
                        egui::TextFormat {
                            font_id: font.clone(),
                            color: foreground,
                            ..Default::default()
                        },
                    );
                }
                job.wrap.max_width = wrap_width;
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            };
            let highlight = ui.painter().add(egui::Shape::Noop);
            let mut text = std::borrow::Cow::Borrowed(block.text.as_str());
            #[cfg(target_os = "android")]
            let previous_clip = ui.clip_rect();
            #[cfg(target_os = "android")]
            let keep_ime_alive =
                ui.memory(|memory| memory.has_focus(edit_id)) && crate::android::keyboard_visible();
            #[cfg(target_os = "android")]
            if keep_ime_alive {
                // A focused editor that slides behind the soft keyboard must
                // still report IME output for one frame while we scroll it
                // above the keyboard (spec 0679).
                let viewport = ui.input(|input| input.viewport_rect());
                ui.set_clip_rect(previous_clip.union(viewport));
            }
            let mut output = egui::TextEdit::multiline(&mut text)
                .id(edit_id)
                .font(font.clone())
                .frame(egui::Frame::NONE)
                .desired_width(w)
                .desired_rows(1)
                .interactive(!locked && !dragging_text)
                .hint_text(crate::i18n::t("block_placeholder"))
                .text_color(foreground)
                .layouter(&mut layouter)
                .show(ui);
            #[cfg(target_os = "android")]
            if keep_ime_alive {
                ui.set_clip_rect(previous_clip);
            }
            #[cfg(target_os = "android")]
            if output.response.has_focus() && crate::android::take_keyboard_opened() {
                ui.scroll_to_rect(
                    output.response.rect.expand2(Vec2::new(0.0, SPACE_16)),
                    Some(egui::Align::BOTTOM),
                );
            }
            if output.response.hovered()
                && let Some(pointer) = ui.ctx().pointer_hover_pos()
            {
                crate::ui::link_preview::request_inline(ui.ctx(), &output, &runs, pointer);
            }
            *selection_layout.borrow_mut() = Some(super::selection::SelectionLayout {
                galley: output.galley.clone(),
                origin: output.galley_pos,
                clip: ui.clip_rect().intersect(output.text_clip_rect),
                highlight,
            });
            let press_id = super::selection::text_press_id(&page_id_for_edit);
            if (output.response.is_pointer_button_down_on() || output.response.hovered())
                && let Some(press) = ui.input(|input| {
                    // Touch generates a primary pointer press too. Leave finger
                    // gestures with the enclosing egui scroll area and text editor.
                    (input.pointer.primary_pressed()
                        && !input.any_touches()
                        && !input
                            .events
                            .iter()
                            .any(|event| matches!(event, egui::Event::Touch { .. })))
                    .then(|| input.pointer.press_origin())
                    .flatten()
                })
                && output.response.rect.contains(press)
            {
                let offset = output
                    .galley
                    .cursor_from_pos(press - output.galley_pos)
                    .index
                    .0;
                ui.data_mut(|data| data.insert_temp(press_id, (edit_id, offset)));
            }
            if block.kind != BlockKind::Code {
                crate::ui::spellcheck::mark_and_suggest(
                    ui,
                    &mut output,
                    &mut text,
                    &view.settings.spelling,
                    palette.danger,
                    !locked,
                );
            }
            let remote: &[&Awareness] = remote_cursors
                .get(block_id_for_edit.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            draw_remote_cursors(ui, &output.galley, output.galley_pos, remote, palette);
            let mark_at = |pointer: egui::Pos2| {
                let cursor = output.galley.cursor_from_pos(pointer - output.galley_pos);
                let index = cursor.index.0;
                comment_marks
                    .iter()
                    .find(|mark| index >= mark.start && index < mark.end)
            };
            if output.response.clicked()
                && let Some(pointer) = output.response.interact_pointer_pos()
                && let Some(mark) = mark_at(pointer)
            {
                pending_commands
                    .borrow_mut()
                    .push(Command::OpenBlockCommentsAt(
                        block_id_for_edit.clone(),
                        mark.comment_id.clone(),
                    ));
            }
            if output.response.hovered()
                && let Some(pointer) = ui.input(|i| i.pointer.hover_pos())
            {
                if let Some(mark) = mark_at(pointer) {
                    if view.hovered_comment.as_deref() != Some(mark.comment_id.as_str()) {
                        pending_commands
                            .borrow_mut()
                            .push(Command::HoverComment(Some(mark.comment_id.clone())));
                    }
                } else if view
                    .hovered_comment
                    .as_ref()
                    .is_some_and(|id| comment_marks.iter().any(|mark| &mark.comment_id == id))
                {
                    pending_commands
                        .borrow_mut()
                        .push(Command::HoverComment(None));
                }
            } else if view
                .hovered_comment
                .as_ref()
                .is_some_and(|id| comment_marks.iter().any(|mark| &mark.comment_id == id))
            {
                pending_commands
                    .borrow_mut()
                    .push(Command::HoverComment(None));
            }
            if output.response.changed() {
                let text = text.into_owned();
                if block.text != text {
                    block.text.clone_from(&text);
                }
                pending_commands
                    .borrow_mut()
                    .push(Command::CrdtTextChanged {
                        page_id: page_id_for_edit.clone(),
                        block_id: block_id_for_edit.clone(),
                        text,
                    });
            }
            if let Some(range) = output.cursor_range {
                let index = range.primary.index.0;
                let selection_end = (range.primary.index != range.secondary.index)
                    .then_some(range.secondary.index.0);
                let chars = range.as_sorted_char_range();
                let any_click = ui.input(|i| i.pointer.any_click());
                let toolbar_click = any_click
                    && ui
                        .input(|i| i.pointer.interact_pos())
                        .is_some_and(|pointer| {
                            ui.ctx().data(|data| {
                                data.get_temp::<Rect>(egui::Id::unique("block_toolbar_hit"))
                                    .is_some_and(|rect| rect.contains(pointer))
                            })
                        });
                let selection = (block_id_for_edit.clone(), chars.start.0, chars.end.0);
                let matches_inline = view.inline_selection.as_ref() == Some(&selection);
                if chars.start.0 != chars.end.0
                    && !is_selected
                    && (ui.memory(|memory| memory.has_focus(edit_id))
                        || view.block_toolbar_panel.is_some()
                        || toolbar_click
                        || matches_inline)
                    && !ui.input(|i| i.pointer.primary_down())
                {
                    let cursor_rect = output
                        .galley
                        .pos_from_cursor(range.primary)
                        .translate(output.galley_pos.to_vec2());
                    let selection_rect =
                        super::selection_rects(&output.galley, chars.start.0, chars.end.0)
                            .into_iter()
                            .map(|rect| rect.translate(output.galley_pos.to_vec2()))
                            .reduce(Rect::union)
                            .unwrap_or(cursor_rect);
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(egui::Id::unique("block_text_anchor"), selection_rect);
                    });
                    *text_selection.borrow_mut() = Some(TextSelection {
                        block: block_id_for_edit.clone(),
                        start: chars.start.0,
                        end: chars.end.0,
                        rect: selection_rect,
                    });
                    if view.inline_selection.as_ref() != Some(&selection) {
                        pending_commands
                            .borrow_mut()
                            .push(Command::SetInlineSelection {
                                block: selection.0,
                                start: selection.1,
                                end: selection.2,
                            });
                    }
                }
                pending_commands.borrow_mut().push(Command::CrdtCursor {
                    page_id: page_id_for_edit.clone(),
                    block_id: block_id_for_edit.clone(),
                    index,
                    selection_end,
                });
            }
            // Keep the press caret even if moving and releasing arrive in one frame.
            if !dragging_text
                && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| {
                    p.y < output.response.rect.top() || p.y > output.response.rect.bottom()
                })
                && let Some((owner, offset)) =
                    ui.data(|data| data.get_temp::<(egui::Id, usize)>(press_id))
                && owner == edit_id
            {
                drag_origin.set(Some(offset));
                output.state.cursor.set_char_range(None);
                output.state.clone().store(ui.ctx(), edit_id);
                ui.memory_mut(|memory| memory.surrender_focus(edit_id));
            }
            output
        };

        // Two-stage select-all (spec-157): the first Ctrl+A belongs to the
        // text editor and selects the block's text; a second Ctrl+A while the
        // whole text is selected promotes the selection to the whole page.
        if !locked && ui.memory(|m| m.has_focus(edit_id)) {
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    egui::Id::unique("block_text_focus"),
                    block_id_for_edit.clone(),
                );
            });
            ui.ctx().data_mut(|data| {
                data.insert_temp(egui::Id::unique("block_editor_focused"), true);
            });
            let selected_chars = egui::TextEdit::load_state(ui.ctx(), edit_id)
                .and_then(|state| state.cursor.char_range())
                .map(|range| {
                    let range = range.as_sorted_char_range();
                    (range.start.0, range.end.0)
                });
            let stage = select_all_stage(
                block.text.chars().count(),
                selected_chars,
                !view.page_selection.is_empty(),
            );
            if stage == SelectAllStage::Blocks
                && ui.input(|i| {
                    i.modifiers.command
                        && !i.modifiers.shift
                        && !i.modifiers.alt
                        && i.key_pressed(egui::Key::A)
                })
            {
                ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::A);
                });
                ui.memory_mut(|memory| memory.surrender_focus(edit_id));
                commands.push(Command::SelectAllBlocks);
            }
            if !view.page_selection.is_empty()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::C))
            {
                commands.push(Command::CopyBlockSelection);
            }
            if let Some((start, end)) = selected_chars.filter(|(start, end)| start != end) {
                apply_inline_shortcuts(ui, &block.id, start, end, commands);
            }
        }

        let mut edit_response: Option<egui::widgets::text_edit::TextEditOutput> = None;
        match block.kind {
            BlockKind::Image => {
                ui.vertical(|ui| {
                    super::images::render(ui, block, view, width, !locked, palette, commands);
                });
            }
            BlockKind::Divider => {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(width, BLOCK_DIVIDER_HEIGHT), Sense::hover());
                ui.painter().hline(
                    rect.x_range(),
                    rect.center().y,
                    Stroke::new(STROKE_HAIRLINE, palette.border),
                );
            }
            BlockKind::Todo => {
                let checked = block.checked;
                let check =
                    icon_button(ui, BLOCK_TODO_SIZE, palette, move |painter, rect, color| {
                        let tint = if checked { palette.accent } else { color };
                        draw_check_box(painter, rect, checked, tint);
                    });
                if check.clicked() && !locked {
                    commands.push(Command::ToggleTodo(block.id.clone()));
                }
                ui.add_space(SPACE_6);
                edit_response = Some(edit(
                    ui,
                    block,
                    body_font(view, BLOCK_SMALL_SIZE),
                    width - SPACE_26,
                ));
            }
            BlockKind::Bulleted => {
                let (rect, _) = ui
                    .allocate_exact_size(Vec2::new(SPACE_20, BLOCK_CONTROL_HEIGHT), Sense::hover());
                draw_bullet_dot(ui.painter(), rect, palette.accent);
                edit_response = Some(edit(
                    ui,
                    block,
                    body_font(view, BLOCK_SMALL_SIZE),
                    width - BLOCK_CONTROL_WIDTH,
                ));
            }
            BlockKind::Numbered => {
                *numbered += 1;
                let n = *numbered;
                let (rect, _) = ui
                    .allocate_exact_size(Vec2::new(SPACE_20, BLOCK_CONTROL_HEIGHT), Sense::hover());
                draw_glyph_centered(
                    ui.painter(),
                    rect,
                    &format!("{n}."),
                    BLOCK_SMALL_SIZE,
                    palette.text,
                );
                edit_response = Some(edit(
                    ui,
                    block,
                    body_font(view, BLOCK_SMALL_SIZE),
                    width - BLOCK_CONTROL_WIDTH,
                ));
            }
            BlockKind::Quote => {
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(BLOCK_BULLET_SIZE, BLOCK_CONTROL_HEIGHT),
                    Sense::hover(),
                );
                ui.painter().vline(
                    rect.center().x,
                    rect.y_range(),
                    Stroke::new(SPACE_4, palette.text),
                );
                ui.add_space(SPACE_8);
                edit_response = Some(edit(
                    ui,
                    block,
                    body_font(view, BLOCK_BODY_SIZE),
                    width - SPACE_16,
                ));
            }
            BlockKind::Callout => {
                egui::Frame::NONE
                    .fill(palette.callout)
                    .corner_radius(CornerRadius::same(ROW_RADIUS))
                    .inner_margin(Margin::same(BLOCK_CALLOUT_PADDING as i8))
                    .show(ui, |ui| {
                        ui.set_width(width - 2.0 * BLOCK_CALLOUT_PADDING);
                        ui.horizontal(|ui| {
                            let (icon, _) = ui.allocate_exact_size(
                                Vec2::new(BLOCK_TODO_SIZE, BLOCK_TODO_SIZE),
                                Sense::hover(),
                            );
                            draw_page(ui.painter(), icon, palette.muted);
                            ui.add_space(SPACE_8);
                            edit_response = Some(edit(
                                ui,
                                block,
                                body_font(view, BLOCK_SMALL_SIZE),
                                width - SPACE_70,
                            ));
                        });
                    });
            }
            BlockKind::Code => {
                egui::Frame::NONE
                    .fill(palette.code_bg)
                    .corner_radius(CornerRadius::same(ROW_RADIUS))
                    .inner_margin(Margin::same(BLOCK_CODE_PADDING as i8))
                    .show(ui, |ui| {
                        ui.set_width(width - 2.0 * BLOCK_CODE_PADDING);
                        edit_response = Some(edit(
                            ui,
                            block,
                            FontId::monospace(BLOCK_MONO_SIZE),
                            width - 2.0 * BLOCK_CODE_PADDING,
                        ));
                    });
            }
            BlockKind::Paragraph
            | BlockKind::Heading1
            | BlockKind::Heading2
            | BlockKind::Heading3
            | BlockKind::Heading4
            | BlockKind::Table
            | BlockKind::TableRow
            | BlockKind::Toggle
            | BlockKind::ChildPage
            | BlockKind::ColumnList
            | BlockKind::Column
            | BlockKind::Unsupported => {
                let font = if block.kind.is_heading() {
                    strong_font(block.kind.font_size())
                } else {
                    body_font(view, BLOCK_SMALL_SIZE)
                };
                edit_response = Some(edit(ui, block, font, width));
            }
        }

        let hovering_text = edit_response.as_ref().is_some_and(|edit| {
            ui.input(|input| input.pointer.hover_pos())
                .is_some_and(|pointer| {
                    let bounds = Rect::from_min_max(
                        Pos2::new(plus_rect.left(), edit.response.rect.top()),
                        edit.response.rect.max,
                    );
                    bounds.contains(pointer) && ui.clip_rect().contains(pointer)
                })
        });
        if !locked {
            let center_y = edit_response
                .as_ref()
                .filter(|_| !block.text.is_empty())
                .and_then(|edit| {
                    edit.galley
                        .rows
                        .first()
                        .map(|row| edit.galley_pos.y + row.rect().center().y)
                })
                .unwrap_or(plus_rect.center().y);
            let plus_rect = plus_rect.translate(egui::vec2(0.0, center_y - plus_rect.center().y));
            let handle_rect =
                handle_rect.translate(egui::vec2(0.0, center_y - handle_rect.center().y));
            let plus = ui
                .interact(
                    plus_rect,
                    ui.make_persistent_id(("block_plus", &block.id)),
                    Sense::click(),
                )
                .on_hover_text("Click to add a block below · Alt-click to add above");
            let handle = ui
                .interact(
                    handle_rect,
                    ui.make_persistent_id(("block_handle", &block.id)),
                    Sense::click_and_drag(),
                )
                .on_hover_text(i18n::t("block_handle_hint"));
            handle.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, i18n::t("block_actions"))
            });
            if plus.hovered() {
                ui.painter()
                    .rect_filled(plus_rect, CornerRadius::same(4), palette.hover);
                draw_plus(ui.painter(), plus_rect, palette.text);
            } else if hover || hovering_text || action_selected || handle.dragged() {
                draw_plus(ui.painter(), plus_rect, palette.muted);
            }
            if handle.hovered() || handle.dragged() || handle.has_focus() || action_selected {
                ui.painter()
                    .rect_filled(handle_rect, CornerRadius::same(4), palette.hover);
                draw_dots(ui.painter(), handle_rect, palette.text);
            } else if hover || hovering_text {
                draw_dots(ui.painter(), handle_rect, palette.muted);
            }
            if plus.clicked() {
                let above = ui.input(|i| i.modifiers.alt);
                commands.push(Command::AddBlock {
                    block: block.id.clone(),
                    above,
                    pos: menu_pos,
                });
            }
            if handle.drag_started() {
                commands.push(Command::StartBlockDrag(block.id.clone()));
            } else if handle.clicked() {
                commands.push(open_actions(handle_rect.right_top()));
            }
        }

        commands.append(&mut pending_commands.into_inner());

        if !locked {
            if let Some(ref resp) = edit_response
                && backspace_on_empty(ui, &resp.response, &block.text)
                && block_count > 1
            {
                delete_empty = true;
            }
            if let Some(ref resp) = edit_response
                && resp.response.clicked()
                && !ui.input(|i| i.modifiers.shift)
            {
                commands.push(Command::ClearBlockSelection);
            }
            if let Some((kind, prefix)) = markdown_prefix(&block.text) {
                commands.push(Command::ApplyMarkdown {
                    block: block.id.clone(),
                    kind,
                    prefix: prefix.to_string(),
                });
            } else if block.text.starts_with('/')
                && !(view.slash_actions && view.slash_for.as_deref() == Some(block.id.as_str()))
                && view.slash_dismissed.as_deref() != Some(block.id.as_str())
            {
                let query = block
                    .text
                    .trim_start_matches('/')
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string();
                let pos = edit_response.as_ref().map_or(menu_pos, |resp| {
                    resp.response.rect.left_bottom() + Vec2::new(0.0, SPACE_4)
                });
                commands.push(Command::OpenSlash {
                    block: block.id.clone(),
                    pos,
                    query,
                    actions: false,
                });
            }
        }
        let _ = index;
    });
    if let Some(highlight) = row_highlight {
        let left = row_rect.left() + 2.0 * BLOCK_CONTROL_WIDTH + BLOCK_CONTROL_GAP;
        let bounds = Rect::from_min_max(
            Pos2::new(left, row_rect.top()),
            Pos2::new(
                row_rect.right(),
                body.response.rect.bottom().max(row_rect.bottom()),
            ),
        );
        let base = egui::Shape::rect_filled(
            bounds,
            ROW_RADIUS,
            block_fill.unwrap_or(Color32::TRANSPARENT),
        );
        let selection =
            egui::Shape::rect_filled(bounds, ROW_RADIUS, palette.accent.gamma_multiply(0.18));
        ui.painter().set(
            highlight,
            if action_selected {
                egui::Shape::Vec(vec![base, selection])
            } else {
                base
            },
        );
    }
    if view.drag_from.as_deref() == Some(block.id.as_str())
        && let Some(pointer) = ui.ctx().pointer_interact_pos()
    {
        // Live drag preview: a floating copy of the block follows the pointer
        // while the insertion line marks the drop target (spec-057).
        let ghost = Rect::from_min_size(
            pointer + Vec2::new(SPACE_18, SPACE_8),
            Vec2::new(
                (width * 0.8).clamp(DRAG_GHOST_MIN_WIDTH, DRAG_GHOST_MAX_WIDTH),
                BLOCK_ROW_HEIGHT,
            ),
        );
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("block_drag_ghost"),
        ));
        painter.rect(
            ghost,
            CornerRadius::same(ROW_RADIUS),
            palette.content,
            Stroke::new(STROKE_HAIRLINE, palette.accent),
            egui::StrokeKind::Inside,
        );
        let label = if block.text.is_empty() {
            "Empty block".to_string()
        } else {
            block.text.lines().next().unwrap_or("").to_string()
        };
        painter.text(
            ghost.min + Vec2::new(SPACE_12, BLOCK_ROW_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(FONT_ROW),
            palette.text,
        );
    }
    if !block.reactions.is_empty() {
        let reactions = reaction_counts(block);
        ui.horizontal(|ui| {
            ui.add_space(gutter + 2.0 * BLOCK_CONTROL_WIDTH + BLOCK_CONTROL_GAP);
            for (emoji, start, end, count) in reactions {
                let mine = block.reactions.iter().any(|reaction| {
                    reaction.emoji == emoji
                        && reaction.start == start
                        && reaction.end == end
                        && reaction.created_by.as_deref() == Some("Local user")
                });
                let chip =
                    super::super::super::widgets::reaction_chip(ui, &emoji, count, mine, palette);
                if chip.on_hover_text("Remove reaction").clicked() {
                    commands.push(Command::ToggleBlockReaction {
                        block: block.id.clone(),
                        start,
                        end,
                        emoji,
                    });
                }
            }
        });
    }

    if comment_count > 0 {
        let y = row_min.y + BLOCK_ROW_HEIGHT / 2.0;
        let counter_x = (row_rect.right() + SPACE_12 + SPACE_20)
            .min(ui.available_rect_before_wrap().right() - SPACE_20);
        let rect = Rect::from_center_size(Pos2::new(counter_x, y), Vec2::new(SPACE_40, SPACE_22));
        let response = ui.interact(
            rect,
            egui::Id::unique(("block_comment_count", block.id.as_str())),
            Sense::click(),
        );
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(4), palette.hover);
        }
        draw_note(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(rect.left() + SPACE_10, rect.center().y),
                Vec2::splat(SPACE_14),
            ),
            palette.muted,
        );
        ui.painter().text(
            rect.right_center() - Vec2::new(SPACE_8, 0.0),
            Align2::RIGHT_CENTER,
            comment_count.to_string(),
            FontId::proportional(FONT_CAPTION),
            palette.muted,
        );
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("block_comment_anchor", block.id.as_str())),
                rect,
            );
        });
        if response.on_hover_text(i18n::t("comments")).clicked() {
            commands.push(Command::OpenBlockComments(block.id.clone()));
        }
    }

    if delete_empty {
        commands.push(Command::BackspaceEmptyBlock(block.id.clone()));
    }
    BlockSelectionState {
        layout: selection_layout.into_inner(),
        text: text_selection.into_inner(),
        drag_origin: drag_origin.get(),
    }
}

/// Draw remote carets and selections at the best available text offset.
///
/// egui's multiline editor exposes a character index but not a per-line rect
/// here, so the marker uses the first-line width. It is a clear presence cue,
/// not a pixel-perfect multi-line caret.
fn markdown_prefix(text: &str) -> Option<(BlockKind, &'static str)> {
    const RULES: &[(&str, BlockKind)] = &[
        ("### ", BlockKind::Heading3),
        ("## ", BlockKind::Heading2),
        ("# ", BlockKind::Heading1),
        ("[] ", BlockKind::Todo),
        ("1. ", BlockKind::Numbered),
        ("* ", BlockKind::Bulleted),
        ("- ", BlockKind::Bulleted),
        ("+ ", BlockKind::Bulleted),
        ("> ", BlockKind::Quote),
        ("\" ", BlockKind::Quote),
        ("---", BlockKind::Divider),
    ];
    RULES
        .iter()
        .find(|(prefix, _)| text.starts_with(prefix))
        .map(|(prefix, kind)| (*kind, *prefix))
}
