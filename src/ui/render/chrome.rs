//! Custom window chrome: the compact tab strip and window controls.
//!
//! The left container is exactly as wide as the sidebar, so the tab strip and
//! back/forward controls start where the content pane starts. The app menu,
//! sidebar toggle, notifications and compose action live inside that container
//! (spec-059).

use crate::model::Workspace;
use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Sense, Vec2};

use crate::ui::constants::{
    BADGE_OFFSET, BADGE_RADIUS, BADGE_SIZE, FONT_MICRO, FONT_ROW, ICON_RADIUS, ICON_SIZE,
    SHOW_EXTRAS_MIN_WIDTH, SPACE_2, SPACE_6, SPACE_8, SPACE_12, TAB_CLOSE_INSET, TAB_CLOSE_SIZE,
    TAB_GAP, TAB_HEIGHT, TAB_ICON_INSET, TAB_LABEL_INSET, TAB_RADIUS, TAB_WIDTH, TITLE_BUTTON_SIZE,
    WINDOW_CONTROL_WIDTH,
};

use super::super::commands::{Command, SidebarCmd};
use super::super::icons::{
    draw_arrow_left, draw_arrow_right, draw_close, draw_glyph_centered, draw_inbox, draw_menu,
    draw_minus, draw_page_icon, draw_panel, draw_pen, draw_plus, draw_square, glyph_button,
    page_icon_letter,
};
use super::super::palette::{Palette, tab_title};
use super::super::view::ChromeView;
use crate::ui::widgets::{name_navigation_row, navigation_hint, paint_control_state};

pub(crate) use crate::ui::constants::{APP_BAR_COMPACT_WIDTH, SIDEBAR_WIDTH, TITLE_BAR_HEIGHT};

/// The animated app-bar container width: it follows the sidebar while open and
/// never drops below the compact width that holds the menu and toggle.
pub fn app_bar_left_width(sidebar_width: f32, animation: f32) -> f32 {
    (sidebar_width * animation.clamp(0.0, 1.0)).max(APP_BAR_COMPACT_WIDTH)
}

/// Reserve the three window controls at the upper-right of the title bar.
pub fn window_controls_rect(bar: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(
            (bar.right() - 3.0 * WINDOW_CONTROL_WIDTH).max(bar.left()),
            bar.top(),
        ),
        bar.right_bottom(),
    )
}

/// Hit-test the inner window edges, including larger diagonal corner targets.
pub fn window_resize_direction(bounds: Rect, pointer: Pos2) -> Option<egui::ResizeDirection> {
    use egui::ResizeDirection::*;
    if !bounds.contains(pointer) {
        return None;
    }
    let west = pointer.x - bounds.left();
    let east = bounds.right() - pointer.x;
    let north = pointer.y - bounds.top();
    let south = bounds.bottom() - pointer.y;
    let corner = |horizontal: f32, vertical: f32| {
        horizontal.max(vertical) <= crate::ui::constants::SPACE_16
            && horizontal.min(vertical) <= SPACE_8
    };
    if corner(west, north) {
        Some(NorthWest)
    } else if corner(east, north) {
        Some(NorthEast)
    } else if corner(west, south) {
        Some(SouthWest)
    } else if corner(east, south) {
        Some(SouthEast)
    } else if west <= SPACE_8 {
        Some(West)
    } else if east <= SPACE_8 {
        Some(East)
    } else if north <= SPACE_8 {
        Some(North)
    } else if south <= SPACE_8 {
        Some(South)
    } else {
        None
    }
}

fn window_resize_target(ctx: &egui::Context) -> Option<egui::ResizeDirection> {
    let pointer = ctx.input(|input| {
        let viewport = input.viewport();
        if viewport.maximized == Some(true) || viewport.fullscreen == Some(true) {
            return None;
        }
        input.pointer.hover_pos()
    })?;
    window_resize_direction(ctx.content_rect(), pointer)
}

pub(crate) fn resize_window_from_edges(ctx: &egui::Context) {
    use egui::{CursorIcon, ResizeDirection::*};
    if let Some(direction) = window_resize_target(ctx) {
        ctx.set_cursor_icon(match direction {
            East | West => CursorIcon::ResizeHorizontal,
            North | South => CursorIcon::ResizeVertical,
            NorthEast | SouthWest => CursorIcon::ResizeNeSw,
            NorthWest | SouthEast => CursorIcon::ResizeNwSe,
        });
        if ctx.input(|input| input.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
}

pub(crate) fn render_title_bar(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ChromeView<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
    left_width: f32,
) {
    let h = TITLE_BAR_HEIGHT;
    let left = left_width.max(APP_BAR_COMPACT_WIDTH);
    let bar = ui.max_rect();
    let controls = window_controls_rect(bar);
    let strip = Rect::from_min_max(bar.min, Pos2::new(controls.left(), bar.bottom()));
    let mut strip_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("title_strip")
            .max_rect(strip),
    );
    strip_ui.set_clip_rect(ui.clip_rect().intersect(strip));
    let strip_response = strip_ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_2;

        // Sidebar-width container: app menu, toggle, then notifications and
        // compose pinned to its right edge.
        ui.allocate_ui_with_layout(
            Vec2::new(left, h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(left);
                ui.add_space(SPACE_6);
                let menu = glyph_button(
                    ui,
                    Vec2::new(TITLE_BUTTON_SIZE, h - SPACE_6),
                    palette,
                    draw_menu,
                )
                .on_hover_text("Menu");
                if menu.clicked() {
                    commands.push(Command::OpenAppMenu);
                }
                let panel = glyph_button(
                    ui,
                    Vec2::new(TITLE_BUTTON_SIZE, h - SPACE_6),
                    palette,
                    draw_panel,
                )
                .on_hover_text("Show / hide sidebar (Ctrl+\\)");
                if panel.clicked() {
                    commands.push(Command::Sidebar(SidebarCmd::Toggle));
                }
                let controls = TITLE_BUTTON_SIZE + TITLE_BUTTON_SIZE + SPACE_6;
                let show_extras = left >= SHOW_EXTRAS_MIN_WIDTH;
                let spacer = if show_extras {
                    (left - SPACE_6 - TITLE_BUTTON_SIZE - TITLE_BUTTON_SIZE - controls - SPACE_8)
                        .max(0.0)
                } else {
                    0.0
                };
                ui.add_space(spacer);
                if show_extras {
                    let inbox = glyph_button(
                        ui,
                        Vec2::new(TITLE_BUTTON_SIZE, h - SPACE_6),
                        palette,
                        draw_inbox,
                    )
                    .on_hover_text("Inbox");
                    if view.inbox_unread > 0 {
                        let badge = Rect::from_center_size(
                            Pos2::new(
                                inbox.rect.right() - BADGE_OFFSET,
                                inbox.rect.top() + BADGE_OFFSET,
                            ),
                            Vec2::splat(BADGE_SIZE),
                        );
                        ui.painter()
                            .circle_filled(badge.center(), BADGE_RADIUS, palette.danger);
                        draw_glyph_centered(
                            ui.painter(),
                            badge,
                            &view.inbox_unread.min(9).to_string(),
                            FONT_MICRO,
                            egui::Color32::WHITE,
                        );
                    }
                    if inbox.clicked() {
                        commands.push(Command::OpenInbox);
                    }
                    let compose = glyph_button(
                        ui,
                        Vec2::new(TITLE_BUTTON_SIZE, h - SPACE_6),
                        palette,
                        draw_pen,
                    )
                    .on_hover_text("New page, chat, meeting note or database");
                    if compose.clicked() {
                        commands.push(Command::ToggleComposeMenu);
                    }
                }
            },
        );

        // Outside the sidebar container: back/forward, the tab strip and "+".
        if glyph_button(
            ui,
            Vec2::new(TITLE_BUTTON_SIZE, h),
            palette,
            draw_arrow_left,
        )
        .clicked()
        {
            commands.push(Command::GoBack);
        }
        if glyph_button(
            ui,
            Vec2::new(TITLE_BUTTON_SIZE, h),
            palette,
            draw_arrow_right,
        )
        .clicked()
        {
            commands.push(Command::GoForward);
        }
        ui.add_space(SPACE_12);

        let focus_in_editor = ui.ctx().data(|data| {
            data.get_temp::<bool>(egui::Id::unique("block_editor_focused"))
                .unwrap_or(false)
        });
        let pointer_on_bar = ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|position| position.y <= h)
        });
        let hide_tabs = view.auto_hide_tabs && focus_in_editor && !pointer_on_bar;
        // Keep an empty grip even when the tabs fill the strip.
        let available =
            (ui.available_width() - TITLE_BUTTON_SIZE - SPACE_2 - WINDOW_CONTROL_WIDTH).max(0.0);
        if !hide_tabs && available > 0.0 && !view.tabs.is_empty() {
            let tab_width =
                (view.tabs.len() as f32 * (TAB_WIDTH + TAB_GAP + SPACE_2)).min(available);
            crate::ui::autoscroll::ScrollArea::horizontal()
                .id_salt("title_tabs")
                .max_width(tab_width)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(tab_width, h),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            for (i, tab_id) in view.tabs.iter().enumerate().filter(|_| !hide_tabs) {
                                let active = i == view.active_tab;
                                let label = if view.library_open && active {
                                    "Library".to_string()
                                } else {
                                    ws.page(tab_id)
                                        .map(|p| tab_title(&p.title))
                                        .unwrap_or_else(|| "Untitled".to_string())
                                };
                                let icon = if view.library_open && active {
                                    String::new()
                                } else {
                                    ws.page(tab_id).map(|p| p.icon.clone()).unwrap_or_default()
                                };
                                let (tab_rect, response) = ui.allocate_exact_size(
                                    Vec2::new(TAB_WIDTH, TAB_HEIGHT),
                                    Sense::click(),
                                );
                                if active || response.hovered() {
                                    ui.painter().rect_filled(
                                        tab_rect,
                                        CornerRadius::same(TAB_RADIUS),
                                        palette.hover,
                                    );
                                }
                                name_navigation_row(&response, &label);
                                paint_control_state(ui, &response, TAB_RADIUS, palette);
                                let icon_rect = Rect::from_min_size(
                                    Pos2::new(
                                        tab_rect.left() + TAB_ICON_INSET,
                                        tab_rect.center().y - ICON_SIZE / 2.0,
                                    ),
                                    Vec2::splat(ICON_SIZE),
                                );
                                draw_page_icon(
                                    ui.painter(),
                                    icon_rect,
                                    &page_icon_letter(&icon, &label),
                                    palette,
                                    false,
                                );
                                ui.painter().text(
                                    tab_rect.min + Vec2::new(TAB_LABEL_INSET, TAB_HEIGHT / 2.0),
                                    Align2::LEFT_CENTER,
                                    &label,
                                    FontId::proportional(FONT_ROW),
                                    palette.text,
                                );
                                let close_rect = Rect::from_center_size(
                                    Pos2::new(
                                        tab_rect.right() - TAB_CLOSE_INSET,
                                        tab_rect.center().y,
                                    ),
                                    Vec2::splat(TAB_CLOSE_SIZE),
                                );
                                let close = ui.interact(
                                    close_rect,
                                    ui.scope_id().with(("close_tab", i)),
                                    Sense::click(),
                                );
                                let close =
                                    navigation_hint(close, &crate::i18n::ui_text("Close tab"));
                                paint_control_state(ui, &close, ICON_RADIUS, palette);
                                draw_glyph_centered(
                                    ui.painter(),
                                    close_rect,
                                    "×",
                                    FONT_ROW,
                                    if close.hovered() {
                                        palette.text
                                    } else {
                                        palette.muted
                                    },
                                );
                                if close.clicked() {
                                    commands.push(Command::CloseTab(i));
                                } else if response.clicked() && !active {
                                    commands.push(Command::SelectTab(i));
                                }
                                ui.add_space(TAB_GAP);
                            }
                        },
                    );
                });
        }
        // The "+" opens the "Open in new tab…" switcher, not a blank page.
        let new_tab = glyph_button(ui, Vec2::new(TITLE_BUTTON_SIZE, h), palette, draw_plus);
        let end = new_tab.rect.right();
        if navigation_hint(new_tab, &crate::i18n::t("open_in_new_tab")).clicked() {
            commands.push(Command::OpenNewTab);
        }
        end
    });

    let grip = Rect::from_min_max(
        Pos2::new(strip_response.inner, strip.top()),
        strip.right_bottom(),
    );
    if grip.is_positive() {
        let drag = ui.interact(grip, ui.scope_id().with("window_drag"), Sense::DRAG);
        if drag.drag_started_by(egui::PointerButton::Primary)
            && window_resize_target(ui.ctx()).is_none()
        {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
    }

    let mut controls_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("window_controls")
            .max_rect(controls)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    controls_ui.set_clip_rect(ui.clip_rect().intersect(controls));
    let ui = &mut controls_ui;
    let click_resizes = window_resize_target(ui.ctx()).is_some();
    ui.spacing_mut().item_spacing.x = 0.0;
    for (draw, command) in [
        (
            draw_close as fn(&egui::Painter, Rect, egui::Color32),
            Command::WindowClose,
        ),
        (draw_square, Command::WindowMaximize),
        (draw_minus, Command::WindowMinimize),
    ] {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(WINDOW_CONTROL_WIDTH, h), Sense::CLICK);
        paint_control_state(ui, &response, ICON_RADIUS, palette);
        draw(
            ui.painter(),
            rect,
            if response.hovered() {
                palette.text
            } else {
                palette.muted
            },
        );
        if response.clicked() && !click_resizes {
            commands.push(command);
        }
    }
}
