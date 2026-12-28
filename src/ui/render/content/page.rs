//! Page header, breadcrumbs and page body entry point.

use crate::i18n;
use crate::model::{Block, BlockKind, Workspace};
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::{HashMap, HashSet};

use super::super::super::commands::{Command, SidebarCmd};
use super::super::super::icons::{
    draw_arrow_right, draw_close, draw_ellipsis, draw_link, draw_page_icon, draw_plus, draw_share,
    favorite_glyph, galley_ink_bounds, glyph_button, page_icon_letter,
};
use super::super::super::palette::{Palette, strong_font};
use super::super::database::{render_database, snapshot as database_snapshot, view_selection_id};
use super::super::library::render_library;
use super::ContentView;
use super::blocks::{TextSelection, render_block};
use super::heights::HeightIndex;
use super::page_comments::{
    CommentComposerContext, render_block_comments_popup, render_comment_composer,
    render_comment_rows,
};
use super::selection::SelectionLayout;
use super::toolbar::render_block_toolbar;
use crate::ui::block_selection::{BlockTextPoint, BlockTextSelection};
use crate::ui::constants::{
    BLOCK_CONTROL_GAP, BLOCK_CONTROL_WIDTH, BLOCK_GAP, BLOCK_HEADING_GAP, BLOCK_ROW_HEIGHT,
    BREADCRUMB_ACTION_GAP, BREADCRUMB_ACTION_HEIGHT, BREADCRUMB_ACTION_SIZE, BREADCRUMB_GAP,
    BREADCRUMB_HEIGHT, BREADCRUMB_ICON_SIZE, BREADCRUMB_LABEL_MAX_WIDTH, BREADCRUMB_PADDING,
    CONTENT_BOTTOM_SPACE, CONTENT_COLUMN_MAX, CONTENT_COLUMN_MIN, CONTENT_GUTTER,
    CONTENT_SIDE_MARGIN, CONTENT_TOP_SPACE, FONT_PAGE_TITLE, FONT_ROW, ICON_RADIUS, ICON_SIZE,
    PAGE_DISCUSSION_GAP, PAGE_ICON_ACTION_GAP, PAGE_ICON_SIZE, PAGE_TITLE_BOTTOM, SPACE_2, SPACE_4,
    SPACE_6, SPACE_8, SPACE_12, SPACE_16, SPACE_18, SPACE_20, SPACE_24, SPACE_26, STROKE_HAIRLINE,
};
pub(crate) fn render_content(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ContentView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let _span = tracing::trace_span!("ui.render_content").entered();
    ws.ensure_data_sources();
    ws.ensure_views();
    render_page_bar(ui, ws, view, palette, commands);
    if view.library_open {
        render_library(ui, ws, view, palette, commands);
    } else {
        super::super::library::render_with_peek(ui, ws, view, palette, commands, render_document);
    }
}

fn render_document(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ContentView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let full_width = ui.available_width();
    let column_width = if view.settings.appearance.full_width {
        (full_width - CONTENT_SIDE_MARGIN).max(CONTENT_COLUMN_MIN)
    } else {
        (full_width - CONTENT_SIDE_MARGIN).clamp(CONTENT_COLUMN_MIN, CONTENT_COLUMN_MAX)
    };
    let gutter = CONTENT_GUTTER.min(full_width / 4.0);
    let column_width = column_width.min((full_width - gutter * 2.0).max(1.0));
    let pad = ((full_width - column_width) / 2.0 - gutter).max(0.0);
    crate::ui::autoscroll::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let cover = ws.page(&view.current_page).and_then(|page| {
                crate::ui::cover::render_cover(ui, page, &ws.settings.id, palette, commands)
            });
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(column_width + gutter);
                    if cover.is_none() {
                        ui.add_space(CONTENT_TOP_SPACE);
                    }
                    render_page(ui, ws, view, column_width, gutter, cover, palette, commands);
                    ui.add_space(CONTENT_BOTTOM_SPACE);
                });
            });
        });
}

fn render_page_bar(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ContentView,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let (bar, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), BREADCRUMB_HEIGHT),
        Sense::hover(),
    );
    ui.painter().hline(
        bar.x_range(),
        bar.bottom() - STROKE_HAIRLINE / 2.0,
        Stroke::new(STROKE_HAIRLINE, palette.border),
    );
    // Paint the divider inside the same rectangle used to center the controls.
    let band = bar.shrink2(Vec2::new(
        BREADCRUMB_PADDING,
        (BREADCRUMB_HEIGHT - BREADCRUMB_ACTION_HEIGHT) / 2.0,
    ));
    let share_label = i18n::t("share");
    let label = ui.painter().layout_no_wrap(
        share_label.clone(),
        FontId::proportional(FONT_ROW),
        Color32::PLACEHOLDER,
    );
    let share_width = BREADCRUMB_ACTION_HEIGHT + SPACE_4 + label.size().x + SPACE_6;
    let icon_count = if view.library_open { 2.0 } else { 3.0 };
    let actions_width = share_width + icon_count * (BREADCRUMB_ACTION_SIZE + BREADCRUMB_ACTION_GAP);
    let split = (band.right() - actions_width).max(band.left());
    let crumbs_rect = Rect::from_min_max(
        band.min,
        Pos2::new(
            (split - BREADCRUMB_ACTION_GAP).max(band.left()),
            band.bottom(),
        ),
    );
    let actions_rect = Rect::from_min_max(Pos2::new(split, band.top()), band.max);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut crumbs_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("page_breadcrumbs")
            .max_rect(crumbs_rect)
            .layout(layout),
    );
    crumbs_ui.set_clip_rect(ui.clip_rect().intersect(crumbs_rect));
    crumbs_ui.spacing_mut().item_spacing.x = BREADCRUMB_GAP;
    if !view.sidebar_open
        && glyph_button(
            &mut crumbs_ui,
            Vec2::splat(SPACE_20),
            palette,
            draw_arrow_right,
        )
        .on_hover_text("Show sidebar")
        .clicked()
    {
        commands.push(Command::Sidebar(SidebarCmd::Toggle));
    }
    if view.library_open {
        breadcrumb_chip(&mut crumbs_ui, "", "Library", palette);
    } else {
        let chain = crumb_chain(ws, &view.current_page);
        let root = breadcrumb_chip(&mut crumbs_ui, &ws.settings.icon, &ws.name, palette);
        breadcrumb_menu(&root, ws, view, None, true, palette, commands);
        for page in chain {
            let (rect, _) = crumbs_ui
                .allocate_exact_size(Vec2::new(SPACE_6, BREADCRUMB_ACTION_HEIGHT), Sense::hover());
            crumbs_ui.painter().line_segment(
                [
                    rect.center() + Vec2::new(-2.0, 5.0),
                    rect.center() + Vec2::new(2.0, -5.0),
                ],
                Stroke::new(STROKE_HAIRLINE, palette.border),
            );
            let chip = breadcrumb_chip(&mut crumbs_ui, &page.icon, &page.title, palette);
            breadcrumb_menu(
                &chip,
                ws,
                view,
                page.parent.as_deref(),
                false,
                palette,
                commands,
            );
            if chip.clicked() {
                egui::Popup::close_all(ui.ctx());
                commands.push(Command::SelectPage(page.id.clone()));
            }
        }
    }

    let mut actions_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("page_bar_actions")
            .max_rect(actions_rect)
            .layout(layout),
    );
    actions_ui.set_clip_rect(ui.clip_rect().intersect(actions_rect));
    actions_ui.spacing_mut().item_spacing.x = BREADCRUMB_ACTION_GAP;
    let (share, response) = actions_ui.allocate_exact_size(
        Vec2::new(share_width, BREADCRUMB_ACTION_HEIGHT),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), &share_label)
    });
    if response.hovered() {
        actions_ui
            .painter()
            .rect_filled(share, CornerRadius::same(ICON_RADIUS), palette.hover);
    }
    let share_icon = Rect::from_min_size(share.min, Vec2::splat(BREADCRUMB_ACTION_HEIGHT));
    draw_share(
        actions_ui.painter(),
        share_icon,
        if response.hovered() {
            palette.text
        } else {
            palette.muted
        },
    );
    paint_bar_label(
        actions_ui.painter(),
        label,
        share_icon.right() + SPACE_4,
        share.center().y,
        palette.text,
    );
    if response.clicked() {
        commands.push(Command::OpenShare);
    }
    let size = Vec2::new(BREADCRUMB_ACTION_SIZE, BREADCRUMB_ACTION_HEIGHT);
    if glyph_button(&mut actions_ui, size, palette, draw_link)
        .on_hover_text("Copy page link")
        .clicked()
    {
        commands.push(Command::CopyPageLink(view.current_page.clone()));
    }
    if !view.library_open
        && glyph_button(
            &mut actions_ui,
            size,
            palette,
            favorite_glyph(
                ws.page(&view.current_page)
                    .is_some_and(|page| page.favorite),
            ),
        )
        .clicked()
    {
        commands.push(Command::Sidebar(SidebarCmd::ToggleFavorite(
            view.current_page.clone(),
        )));
    }
    let more_label = i18n::t("more");
    let more =
        glyph_button(&mut actions_ui, size, palette, draw_ellipsis).on_hover_text(&more_label);
    more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, more.enabled(), &more_label));
    let clicked = more.clicked();
    ui.data_mut(|data| {
        data.insert_temp(egui::Id::unique("page_actions_anchor"), more.rect);
        if clicked {
            data.insert_temp(egui::Id::unique("page_actions_focus"), more.id);
        }
    });
    if clicked {
        commands.push(Command::OpenPageActions);
    }
}

fn paint_bar_label(
    painter: &egui::Painter,
    label: std::sync::Arc<egui::Galley>,
    left: f32,
    center_y: f32,
    color: Color32,
) {
    painter.galley(
        Pos2::new(left, center_y - galley_ink_bounds(&label).center().y),
        label,
        color,
    );
}

fn crumb_chain<'a>(ws: &'a Workspace, id: &str) -> Vec<&'a crate::model::Page> {
    let mut chain = Vec::new();
    let mut cursor = ws.page(id);
    while let Some(page) = cursor {
        if chain.len() == 32 {
            break;
        }
        chain.push(page);
        cursor = page.parent.as_deref().and_then(|id| ws.page(id));
    }
    chain.reverse();
    chain
}

const BREADCRUMB_MENU_WIDTH: f32 = 224.0;
const BREADCRUMB_MENU_ROW: f32 = 28.0;

fn breadcrumb_menu(
    button: &egui::Response,
    ws: &Workspace,
    view: &ContentView,
    parent: Option<&str>,
    grouped: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let state = button.id.with("breadcrumb_hover");
    let entered = button.ctx.data_mut(|data| {
        let was_hovered = data.get_temp::<bool>(state).unwrap_or_default();
        data.insert_temp(state, button.hovered());
        button.hovered() && !was_hovered && !button.clicked()
    });
    let popup_id = button.id.with("breadcrumb_menu");
    let exit_key = popup_id.with("exit_at");
    if let Some(popup) = super::super::super::widgets::menu_popup(button, palette)
        .id(popup_id)
        .open_memory(entered.then_some(egui::SetOpenCommand::Bool(true)))
        .align(egui::RectAlign::BOTTOM_START)
        .width(BREADCRUMB_MENU_WIDTH)
        .show(|ui| breadcrumb_level(ui, ws, view, parent, grouped, palette, commands))
    {
        let (pointer, now) = button
            .ctx
            .input(|input| (input.pointer.hover_pos(), input.time));
        let inside = pointer.is_some_and(|pos| {
            button.rect.contains(pos)
                || popup.response.rect.contains(pos)
                || popup.inner.iter().any(|rect| rect.contains(pos))
        });
        let deadline = button.ctx.data_mut(|data| {
            if inside {
                data.remove::<f64>(exit_key);
                None
            } else {
                let deadline = data.get_temp::<f64>(exit_key).unwrap_or(now + 0.25);
                data.insert_temp(exit_key, deadline);
                Some(deadline)
            }
        });
        if let Some(deadline) = deadline {
            if now >= deadline {
                egui::Popup::close_id(&button.ctx, popup_id);
                button.ctx.request_repaint();
                button.ctx.data_mut(|data| data.remove::<f64>(exit_key));
            } else {
                button
                    .ctx
                    .request_repaint_after(std::time::Duration::from_secs_f64(deadline - now));
            }
        }
    } else {
        button.ctx.data_mut(|data| data.remove::<f64>(exit_key));
    }
}

fn breadcrumb_level(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ContentView,
    parent: Option<&str>,
    grouped: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Vec<Rect> {
    let mut branches = Vec::new();
    const INITIAL_ROWS: usize = 5;
    let mut pages: Vec<_> = ws
        .children(parent)
        .into_iter()
        .filter(|page| !page.archived && !page.trashed)
        .collect();
    if grouped {
        pages.sort_by_key(|page| !view.library_shared.contains(&page.id));
    }
    ui.set_width(BREADCRUMB_MENU_WIDTH);
    let key = ui
        .scope_id()
        .with(("all_breadcrumb_pages", &ws.settings.id, parent));
    let expanded = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(key))
        .unwrap_or_default();
    let count = if expanded {
        pages.len()
    } else {
        pages.len().min(INITIAL_ROWS)
    };
    crate::ui::autoscroll::ScrollArea::vertical()
        .max_height(330.0)
        .show(ui, |ui| {
            let mut headline = None;
            for page in pages.iter().take(count) {
                let shared = view.library_shared.contains(&page.id);
                if grouped && headline != Some(shared) {
                    ui.label(
                        egui::RichText::new(if shared { "Shared" } else { "Private" })
                            .color(palette.muted),
                    );
                    headline = Some(shared);
                }
                let has_children = ws
                    .children(Some(&page.id))
                    .into_iter()
                    .any(|child| !child.trashed && !child.archived);
                let response = breadcrumb_menu_row(ui, page, has_children, palette);
                if response.clicked() {
                    commands.push(Command::SelectPage(page.id.clone()));
                    egui::Popup::close_all(ui.ctx());
                } else if has_children
                    && let Some(branch) =
                        egui::containers::menu::SubMenu::new().show(ui, &response, |ui| {
                            breadcrumb_level(ui, ws, view, Some(&page.id), false, palette, commands)
                        })
                {
                    branches.push(branch.response.rect);
                    branches.extend(branch.inner);
                }
            }
        });
    if count < pages.len()
        && ui
            .button(format!("Show {} more", pages.len() - count))
            .clicked()
    {
        ui.ctx().data_mut(|data| data.insert_temp(key, true));
    }
    branches
}

fn breadcrumb_menu_row(
    ui: &mut egui::Ui,
    page: &crate::model::Page,
    has_children: bool,
    palette: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(
            ui.available_width().min(BREADCRUMB_MENU_WIDTH),
            BREADCRUMB_MENU_ROW,
        ),
        Sense::click(),
    );
    let submenu = egui::containers::menu::SubMenu::id_from_widget_id(response.id);
    if response.hovered() || response.has_focus() || egui::Popup::is_id_open(ui.ctx(), submenu) {
        ui.painter().rect_filled(rect, ICON_RADIUS, palette.hover);
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + SPACE_16, rect.center().y),
        Vec2::splat(BREADCRUMB_ICON_SIZE),
    );
    draw_page_icon(ui.painter(), icon_rect, &page.icon, palette, false);
    let text_left = icon_rect.right() + SPACE_6;
    let trailing = if has_children { SPACE_26 } else { SPACE_8 };
    let label = egui::WidgetText::from(egui::RichText::new(&page.title).size(FONT_ROW))
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (rect.right() - trailing - text_left).max(1.0),
            egui::FontSelection::Default,
        );
    let truncated = label.elided;
    paint_bar_label(
        ui.painter(),
        label,
        text_left,
        rect.center().y,
        palette.text,
    );
    if has_children {
        let chevron = Rect::from_center_size(
            Pos2::new(rect.right() - SPACE_12, rect.center().y),
            Vec2::splat(BREADCRUMB_ICON_SIZE),
        );
        crate::ui::icons::draw_material_icon(
            ui.painter(),
            chevron,
            egui_material_icons::icons::ICON_CHEVRON_RIGHT,
            palette.muted,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), &page.title)
    });
    if truncated {
        response.on_hover_text(&page.title)
    } else {
        response
    }
}

/// Body font for a block, honouring the Appearance & layout choices (spec-013).
pub(super) fn body_font(view: &ContentView, size: f32) -> FontId {
    let size = if view.settings.appearance.small_text {
        size * 0.85
    } else {
        size
    };
    match view.settings.appearance.font {
        crate::model::PageFont::Default => FontId::proportional(size),
        crate::model::PageFont::Serif => FontId::new(size, FontFamily::Name("Serif".into())),
        crate::model::PageFont::Mono => FontId::monospace(size),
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
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, BREADCRUMB_ACTION_HEIGHT), Sense::click());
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
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), text));
    let truncated = label.elided;
    paint_bar_label(
        ui.painter(),
        label,
        rect.left() + SPACE_6 + BREADCRUMB_ICON_SIZE + SPACE_4,
        rect.center().y,
        palette.text,
    );
    if truncated {
        response.on_hover_text(text)
    } else {
        response
    }
}

fn render_subpage_row(
    ui: &mut egui::Ui,
    subpages: &HashMap<String, (String, String)>,
    block: &Block,
    width: f32,
    palette: &Palette,
    commands: &mut Vec<Command>,
) -> Option<SelectionLayout> {
    let (title, icon) = subpages.get(&block.text)?;
    let indent = 2.0 * BLOCK_CONTROL_WIDTH + BLOCK_CONTROL_GAP;
    let width = width - indent;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, BLOCK_ROW_HEIGHT), Sense::click());
        if response.hovered() {
            crate::ui::link_preview::request_page(ui.ctx(), &block.text, rect);
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ICON_RADIUS), palette.hover);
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
        let galley = ui.painter().layout_no_wrap(
            title.clone(),
            FontId::proportional(FONT_ROW),
            palette.text,
        );
        let origin = Pos2::new(
            rect.left() + SPACE_26,
            rect.center().y - galley.size().y / 2.0,
        );
        let highlight = ui.painter().add(egui::Shape::Noop);
        ui.painter().galley(origin, galley.clone(), palette.text);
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
        Some(SelectionLayout {
            galley,
            origin,
            clip: ui.clip_rect().intersect(rect),
            highlight,
        })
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
            commands.push(Command::BeginChildPage(page_id.to_string()));
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub(in crate::ui::render) fn render_page(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ContentView,
    width: f32,
    gutter: f32,
    cover: Option<Rect>,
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
    let selected_view = ui.data(|data| {
        data.get_temp::<String>(view_selection_id(&view.current_page))
    });
    let database = database_snapshot(ws, &view.current_page, selected_view.as_deref());
    let Some(page) = ws.page_mut_untracked(&view.current_page) else {
        ui.label(
            egui::RichText::new("No page selected. Create one from the sidebar.")
                .color(palette.muted),
        );
        return;
    };

    // Big page icon and the very large bold title, aligned with the body text.
    // Clicking the icon opens the emoji / icon / upload picker (spec-013).
    let mut title_top = ui.cursor().top();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(gutter);
        ui.vertical(|ui| {
            ui.set_width(width);
            let origin = ui.next_widget_position();
            let hover_id = ui.scope_id().with(("page_header_hover", &page.id));
            let visible = ui.ctx().pointer_hover_pos().is_some_and(|pointer| {
                ui.clip_rect().contains(pointer)
                    && ui
                        .ctx()
                        .data(|data| data.get_temp::<Rect>(hover_id))
                        .is_some_and(|region| region.contains(pointer))
            });
            if !page.icon.trim().is_empty() {
                let size = Vec2::splat(PAGE_ICON_SIZE);
                let (icon_rect, icon_response) = if let Some(cover) = cover {
                    let anchor = ui.next_widget_position();
                    let rect = Rect::from_center_size(
                        Pos2::new(anchor.x + PAGE_ICON_SIZE / 2.0, cover.bottom()),
                        size,
                    );
                    ui.add_space((rect.bottom() - anchor.y).max(0.0));
                    let response = ui.interact(
                        rect,
                        ui.scope_id().with("overlapping_page_icon"),
                        Sense::click(),
                    );
                    (rect, response)
                } else {
                    ui.allocate_exact_size(size, Sense::click())
                };
                draw_page_icon(ui.painter(), icon_rect, &page.icon, palette, false);
                if icon_response
                    .on_hover_text("Change icon")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.data_mut(|data| {
                        data.insert_temp(
                            egui::Id::unique(("page_icon_anchor", &page.id)),
                            icon_rect.left_bottom(),
                        )
                    });
                    commands.push(Command::OpenIconPicker);
                }
                ui.add_space(PAGE_ICON_ACTION_GAP);
            } else if cover.is_some() {
                ui.add_space(SPACE_16);
            }
            let row = if visible {
                egui::UiBuilder::new()
            } else {
                egui::UiBuilder::new().invisible()
            };
            ui.scope_builder(row, |ui| {
                use crate::ui::widgets::{ButtonStyle, action_button};
                use egui_material_icons::icons::{
                    ICON_CHAT_BUBBLE, ICON_EMOJI_EMOTIONS, ICON_IMAGE,
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_4;
                    if page.icon.trim().is_empty() {
                        let add = action_button(
                            ui,
                            &i18n::t("add_icon"),
                            ButtonStyle::Small,
                            Some(ICON_EMOJI_EMOTIONS),
                            palette,
                        );
                        if add.clicked() {
                            ui.data_mut(|data| {
                                data.insert_temp(
                                    egui::Id::unique(("page_icon_anchor", &page.id)),
                                    add.rect.left_bottom(),
                                )
                            });
                            commands.push(Command::OpenIconPicker);
                        }
                    }
                    if page.cover.is_none()
                        && page.cover_design.is_none()
                        && !page.locked
                        && action_button(
                            ui,
                            &i18n::t("add_cover"),
                            ButtonStyle::Small,
                            Some(ICON_IMAGE),
                            palette,
                        )
                        .clicked()
                    {
                        crate::ui::cover::add_default(page, commands);
                    }
                    if action_button(
                        ui,
                        &i18n::t("add_comment_action"),
                        ButtonStyle::Small,
                        Some(ICON_CHAT_BUBBLE),
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::OpenPageComment);
                    }
                });
            });
            ui.add_space(SPACE_8);
            let editable = !page.locked;
            let title = ui.add(
                egui::TextEdit::singleline(&mut page.title)
                    .interactive(editable)
                    .font(strong_font(FONT_PAGE_TITLE))
                    .frame(egui::Frame::NONE)
                    .desired_width(width)
                    .text_color(palette.text)
                    .hint_text("Untitled"),
            );
            let focus = egui::Id::unique("focus_center_title");
            if editable
                && !ui.is_sizing_pass()
                && ui.data(|data| data.get_temp::<String>(focus)).as_ref() == Some(&page.id)
            {
                title.request_focus();
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), title.id) {
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(page.title.chars().count()),
                        )));
                    egui::TextEdit::store_state(ui.ctx(), title.id, state);
                }
                ui.data_mut(|data| data.remove::<String>(focus));
            }
            title_top = title.rect.top();
            let top = cover.map_or(origin.y - CONTENT_TOP_SPACE, |cover| {
                cover.bottom() - PAGE_ICON_SIZE / 2.0
            });
            let region = Rect::from_min_max(
                Pos2::new(origin.x - SPACE_8, top),
                Pos2::new(origin.x + width, title.rect.bottom() + SPACE_4),
            );
            ui.ctx().data_mut(|data| data.insert_temp(hover_id, region));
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

    let mut numbered: usize = 0;
    let press_id = super::selection::text_press_id(&page.id);
    if ui.input(|input| input.pointer.primary_pressed()) {
        ui.data_mut(|data| data.remove::<(egui::Id, usize)>(press_id));
    }
    let block_count = page.blocks.len();
    let viewport = ui.clip_rect();
    let overscan = (viewport.height() * 1.5).max(400.0);
    let mut drag_origin = view
        .block_text_selection
        .as_ref()
        .filter(|selection| selection.dragging)
        .map(|selection| selection.anchor.clone());
    let virtualized = drag_origin.is_none()
        && view.drag_from.is_none()
        && view.focus_block.is_none()
        && view.slash_for.is_none()
        && view.page_selection.is_empty();
    let mut index = HeightIndex::sync(ui.ctx(), &page.id, &page.blocks);
    if page.show_toc {
        render_heading_rail(ui, page, &index, title_top, palette);
    }
    let content_left = ui.cursor().left();
    let content_right = content_left + width + gutter;
    let body_top = ui.cursor().top();
    ui.set_clip_rect(viewport.intersect(Rect::from_min_max(
        viewport.min,
        Pos2::new(content_right, viewport.bottom()),
    )));
    let start = if virtualized {
        index.start_index(viewport.top() - overscan - ui.cursor().top())
    } else {
        0
    };
    if start > 0 {
        ui.add_space(index.prefix(start));
        numbered = index.numbered_before(start);
    }
    let mut rows = Vec::new();
    let reserve_image_slot = |ui: &mut egui::Ui, page: &str, before: Option<&str>| {
        for _ in view
            .image_drop_slots
            .iter()
            .filter(|slot| slot.page == page && slot.before.as_deref() == before)
        {
            ui.add_space(SPACE_6);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.colored_label(palette.muted, i18n::t("image_drop_loading"));
            });
            ui.add_space(SPACE_6);
        }
    };
    let mut text_selection: Option<TextSelection> = None;
    let mut cursor = start;
    while cursor < block_count
        && (!virtualized || ui.cursor().top() <= viewport.bottom() + overscan)
    {
        let page = &mut **page;
        let first_subpage = cursor == 0 || !page.blocks[cursor - 1].kind.is_child_page();
        let block = &mut page.blocks[cursor];
        reserve_image_slot(ui, &page.id, Some(&block.id));
        if block.kind.is_heading() {
            ui.add_space(BLOCK_HEADING_GAP);
        }
        if block.kind.is_child_page() && first_subpage {
            ui.add_space(SPACE_6);
        }
        let before = ui.cursor().top();
        let layout = if block.kind.is_child_page() {
            render_subpage_row(ui, &subpages, block, width, palette, commands)
        } else {
            let comment_count = comment_counts.get(&block.id).copied().unwrap_or(0);
            let marks = comment_marks
                .get(&block.id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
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
                marks,
            );
            if let Some(offset) = selected.drag_origin {
                drag_origin = Some(BlockTextPoint {
                    block: block.id.clone(),
                    offset,
                });
            }
            if let Some(text) = selected.text {
                text_selection = Some(text);
            }
            selected.layout
        };
        let bottom = ui.cursor().top();
        rows.push((cursor, egui::Rangef::new(before, bottom), layout));
        if block.kind.is_child_page() && cursor + 1 == block_count {
            render_add_subpage_row(ui, width, &page.id, palette, commands);
        }
        index.update(cursor, block, (ui.cursor().top() - before).max(0.0));
        ui.add_space(if block.kind.is_child_page() {
            SPACE_2
        } else {
            BLOCK_GAP
        });
        cursor += 1;
    }
    let trailing = index.total() - index.prefix(cursor);
    if trailing > 0.0 {
        ui.add_space(trailing);
    }
    if cursor == block_count {
        reserve_image_slot(ui, &page.id, None);
    }
    ui.set_clip_rect(viewport);
    let drop_region = viewport.intersect(Rect::from_min_max(
        Pos2::new(content_left, body_top.max(viewport.top())),
        Pos2::new(content_right, viewport.bottom()),
    ));
    let anchor_key = ui.scope_id().with(("image_drop_anchor", &page.id));
    let prior = ui.data_mut(|data| data.remove_temp::<Option<String>>(anchor_key));
    if !page.locked && !page.trashed {
        let pointer = crate::ui::image_drop::pointer(ui.ctx());
        let boundary = pointer
            .filter(|pos| {
                drop_region.contains(*pos) && ui.ctx().layer_id_at(*pos) == Some(ui.layer_id())
            })
            .map(|pos| {
                let next = rows.iter().find(|(_, range, _)| pos.y < range.center());
                let (index, y) = next.map_or_else(
                    || {
                        rows.last()
                            .map_or((0, body_top), |(i, range, _)| (i + 1, range.max))
                    },
                    |(index, range, _)| (*index, range.min),
                );
                (page.blocks.get(index).map(|block| block.id.clone()), y)
            });
        if let Some((before, y)) = &boundary
            && crate::ui::image_drop::hovering_image(ui.ctx())
        {
            ui.data_mut(|data| data.insert_temp(anchor_key, before.clone()));
            ui.painter().line_segment(
                [Pos2::new(content_left, *y), Pos2::new(content_right, *y)],
                egui::Stroke::new(2.0, palette.accent),
            );
        }
        if let Some(before) = boundary
            .map(|(before, _)| before)
            .or_else(|| pointer.is_none().then_some(prior).flatten())
        {
            let files = crate::ui::image_drop::take_dropped_images(ui.ctx());
            if !files.is_empty() {
                commands.push(Command::DropImageFiles(
                    crate::ui::image_drop::ImageDropTarget {
                        page: page.id.clone(),
                        before,
                    },
                    files,
                ));
            }
        }
    }
    index.save(ui.ctx());
    if !ui.input(|input| input.pointer.primary_down()) {
        ui.data_mut(|data| data.remove::<(egui::Id, usize)>(press_id));
    }

    let mut live_selection = None;
    if let Some(anchor) = &drag_origin {
        let dragging = ui.input(|input| input.pointer.primary_down());
        let pointer = ui.ctx().pointer_interact_pos();
        let head = pointer
            .and_then(|pointer| {
                let y = viewport.y_range().clamp(pointer.y);
                rows.iter()
                    .filter_map(|(index, bounds, layout)| {
                        let block = &page.blocks[*index];
                        let layout = layout.as_ref().filter(|_| !block.kind.is_child_page())?;
                        let distance = (bounds.clamp(y) - y).abs();
                        Some((distance, block, layout))
                    })
                    .min_by(|(a, _, _), (b, _, _)| a.total_cmp(b))
                    .map(|(_, block, layout)| BlockTextPoint {
                        block: block.id.clone(),
                        offset: layout.offset(Pos2::new(pointer.x, y)),
                    })
            })
            .or_else(|| {
                view.block_text_selection
                    .as_ref()
                    .map(|selection| selection.head.clone())
            })
            .unwrap_or_else(|| anchor.clone());
        let selection = BlockTextSelection {
            anchor: anchor.clone(),
            head,
            dragging,
        };
        if view.block_text_selection.as_ref() != Some(&selection) {
            commands.push(Command::DragBlockSelection(selection.clone()));
            if !dragging {
                ui.ctx().request_repaint();
            }
        }
        live_selection = Some(selection);
        if dragging && let Some(pointer) = pointer {
            let inset = SPACE_24.min(viewport.height() / 2.0);
            let edge = egui::Rangef::new(viewport.top() + inset, viewport.bottom() - inset);
            let scroll = (edge.clamp(pointer.y) - pointer.y).clamp(-SPACE_24, SPACE_24);
            if scroll != 0.0 {
                ui.scroll_with_delta(Vec2::new(0.0, scroll));
                ui.ctx().request_repaint();
            }
        }
        text_selection = None;
    }

    let active_text_selection = live_selection
        .as_ref()
        .or(view.block_text_selection.as_ref());
    let text_spans_blocks = active_text_selection.is_some_and(|selection| selection.spans_blocks());
    let selected_text = active_text_selection.map(|selection| {
        selection
            .ranges(&page.blocks)
            .into_iter()
            .collect::<HashMap<_, _>>()
    });
    let whole_blocks: HashSet<_> = view.page_selection.iter().map(String::as_str).collect();
    let row_left = ui.max_rect().left() + gutter;
    let mut selection_rect: Option<Rect> = None;
    for (index, bounds, layout) in rows {
        let block = &page.blocks[index];
        let whole = selected_text.is_none() && whole_blocks.contains(block.id.as_str());
        let covered_text = selected_text
            .as_ref()
            .is_some_and(|ranges| ranges.contains_key(&index));
        let range = if let Some(ranges) = &selected_text {
            ranges.get(&index).cloned()
        } else if whole {
            layout.as_ref().map(|layout| 0..layout.galley.end().index.0)
        } else {
            None
        };
        let highlight = layout
            .as_ref()
            .zip(range)
            .and_then(|(layout, range)| layout.paint(ui, range));
        let empty_row = highlight
            .is_none()
            .then_some(())
            .filter(|_| text_spans_blocks && covered_text && block.text.is_empty())
            .and_then(|_| {
                let rect = Rect::from_min_max(
                    Pos2::new(row_left, bounds.min),
                    Pos2::new(row_left + width, bounds.max),
                )
                .intersect(viewport);
                let layout = layout.as_ref()?;
                rect.is_positive().then(|| {
                    layout.paint_row(ui, rect);
                    rect
                })
            });
        let anchor = highlight.or(empty_row).or_else(|| {
            whole
                .then(|| {
                    Rect::from_min_max(
                        Pos2::new(row_left, bounds.min),
                        Pos2::new(row_left + width, bounds.max),
                    )
                    .intersect(viewport)
                })
                .filter(|rect| rect.is_positive())
        });
        if let Some(rect) = anchor {
            selection_rect = Some(selection_rect.map_or(rect, |union| union.union(rect)));
        }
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

    let text_spans_blocks = view
        .block_text_selection
        .as_ref()
        .is_some_and(|selection| selection.spans_blocks());
    let has_block_selection = !view.page_selection.is_empty() || text_spans_blocks;
    if has_block_selection && ui.memory(|memory| memory.focused().is_none()) {
        let (copy, cut, delete) = ui.input_mut(|input| {
            let mut copy = input.consume_key(egui::Modifiers::COMMAND, egui::Key::C);
            let mut cut = false;
            input.events.retain(|event| {
                match event {
                    egui::Event::Copy => copy = true,
                    egui::Event::Cut if view.block_text_selection.is_some() => cut = true,
                    _ => return true,
                }
                false
            });
            let delete = input.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
                || input.consume_key(egui::Modifiers::NONE, egui::Key::Delete);
            (copy, cut, delete)
        });
        if copy || cut {
            commands.push(Command::CopyBlockSelection);
        }
        if cut || delete {
            commands.push(Command::DeleteBlockSelection);
        }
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
        && drag_origin.is_none()
    {
        render_block_toolbar(
            ui.ctx(),
            anchor,
            row_left + width,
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
    if !inside_toolbar
        && has_block_selection
        && drag_origin.is_none()
        && ui.input(|input| {
            input.pointer.primary_clicked()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pointer| viewport.contains(pointer))
        })
    {
        commands.push(Command::ClearBlockSelection);
    }

    // Clicking the empty space after the last block appends one implicitly.
    ui.horizontal(|ui| {
        ui.add_space(gutter);
        let (_, response) = ui.allocate_exact_size(Vec2::new(width, SPACE_24), Sense::click());
        if response.clicked() {
            commands.push(Command::AppendBlock);
        }
    });

    if let Some(database) = &database {
        ui.add_space(PAGE_DISCUSSION_GAP);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(gutter);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.set_clip_rect(ui.clip_rect().intersect(Rect::from_min_max(
                    Pos2::new(ui.cursor().left(), ui.clip_rect().top()),
                    Pos2::new(ui.cursor().left() + width, ui.clip_rect().bottom()),
                )));
                render_database(ui, database, view, width, palette, commands);
            });
        });
    }
}

fn render_heading_rail(
    ui: &mut egui::Ui,
    page: &crate::model::Page,
    heights: &HeightIndex,
    title_top: f32,
    palette: &Palette,
) {
    let headings: Vec<_> = page
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| block.kind.is_heading() && !block.text.trim().is_empty())
        .collect();
    if headings.is_empty() {
        return;
    }
    let viewport = ui.clip_rect();
    let body_top = ui.cursor().top();
    let top = title_top.max(viewport.top() + SPACE_8);
    let steps = ((viewport.bottom() - top) / SPACE_12).floor().max(0.0) as usize;
    let visible = headings.len().min(steps);
    if visible == 0 {
        return;
    }
    let right = viewport.right() - SPACE_8;
    let rect = Rect::from_min_size(
        Pos2::new(right - SPACE_24, top),
        Vec2::new(SPACE_24, visible as f32 * SPACE_12),
    );
    let response = ui.interact(
        rect,
        ui.scope_id().with(("heading_rail", &page.id)),
        Sense::click(),
    );
    let active = headings
        .iter()
        .rposition(|(i, _)| body_top + heights.prefix(*i) <= viewport.top() + SPACE_20)
        .unwrap_or(0);
    let first = active.saturating_sub(visible - 1);
    for (line, (_, block)) in headings.iter().enumerate().skip(first).take(visible) {
        let indent = heading_depth(block.kind) as f32 * SPACE_2;
        ui.painter().hline(
            (right - SPACE_20 + indent)..=right,
            top + ((line - first) as f32 + 0.5) * SPACE_12,
            Stroke::new(
                STROKE_HAIRLINE,
                if line == active {
                    palette.accent
                } else {
                    palette.muted
                },
            ),
        );
    }
    let key = response.id.with("hover");
    let entered = ui.data_mut(|data| {
        let previous = data.get_temp::<bool>(key).unwrap_or_default();
        data.insert_temp(key, response.hovered());
        response.hovered() && !previous && !response.clicked()
    });
    if let Some(selected) = super::super::super::widgets::menu_popup(&response, palette)
        .open_memory(entered.then_some(egui::SetOpenCommand::Bool(true)))
        .align(egui::RectAlign::LEFT_START)
        .show(|ui| {
            ui.set_width(BREADCRUMB_MENU_WIDTH);
            crate::ui::autoscroll::ScrollArea::vertical()
                .max_height(viewport.height() / 2.0)
                .show(ui, |ui| {
                    let mut selected = None;
                    for (ordinal, (index, block)) in headings.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(heading_depth(block.kind) as f32 * SPACE_6);
                            if super::super::super::widgets::menu_button(
                                ui,
                                block.text.trim(),
                                if ordinal == active { "✓" } else { "" },
                                palette,
                            )
                            .clicked()
                            {
                                selected = Some(*index);
                                ui.close();
                            }
                        });
                    }
                    selected
                })
                .inner
        })
        .and_then(|popup| popup.inner)
    {
        let y = body_top + heights.prefix(selected);
        ui.scroll_to_rect(
            Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::splat(1.0)),
            Some(egui::Align::TOP),
        );
    }
}

fn heading_depth(kind: BlockKind) -> usize {
    match kind {
        BlockKind::Heading2 => 1,
        BlockKind::Heading3 => 2,
        BlockKind::Heading4 => 3,
        _ => 0,
    }
}
