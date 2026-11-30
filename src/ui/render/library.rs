// ---- Library view ---------------------------------------------------------

//! Library table: tabs, page rows and the empty state.

use crate::i18n;
use crate::model::Workspace;
use crate::ui::constants as metrics;
use egui::{Align2, Color32, CornerRadius, FontId, Layout, Rect, Sense, Stroke, Vec2};

use super::super::commands::{Command, PeekMode, SidebarCmd};
use super::super::format::format_timestamp;
use super::super::icons::{
    draw_arrow_right, draw_close, draw_link, draw_page, draw_star, icon_button,
};
use super::super::library_filter::pages_for_view;
use super::super::palette::{Palette, strong_font};
use super::super::view::ViewState;
use super::database::header_cell;

fn tab_label(tab: &str) -> String {
    match tab {
        "Recents" => i18n::t("recents"),
        "Favorites" => i18n::t("favorites"),
        "Shared" => i18n::t("shared"),
        "Private" => i18n::t("private"),
        "AI Meeting Notes" => i18n::t("ai_meeting_notes"),
        "Agents" => i18n::t("agents"),
        "Templates" => i18n::t("templates"),
        "Archive" => i18n::t("archive_view"),
        "Trash" => i18n::t("trash"),
        _ => tab.to_string(),
    }
}

pub(super) fn render_library(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    if view
        .peek_page
        .as_deref()
        .is_some_and(|id| ws.page(id).is_some())
    {
        match view.peek_mode {
            PeekMode::Side => {
                let full = ui.available_width();
                let height = ui.available_height();
                let peek_w = (full * 0.42).clamp(360.0, 620.0);
                let table_w = (full - peek_w - 1.0).max(320.0);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(table_w, height),
                        Layout::top_down(egui::Align::Min),
                        |ui| render_library_table(ui, ws, view, palette, commands),
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        Vec2::new(peek_w, height),
                        Layout::top_down(egui::Align::Min),
                        |ui| render_peek_pane(ui, ws, view, palette, commands, peek_w),
                    );
                });
            }
            PeekMode::Center => {
                render_library_table(ui, ws, view, palette, commands);
                render_center_peek(ui, ws, view, palette, commands);
            }
            PeekMode::FullPage | PeekMode::NewTab => {
                render_library_table(ui, ws, view, palette, commands);
            }
        }
    } else {
        render_library_table(ui, ws, view, palette, commands);
    }
}

fn render_library_table(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let full = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.add_space(96.0);
        ui.vertical(|ui| {
            ui.set_width(full - 192.0);
            ui.add_space(40.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Library")
                        .font(strong_font(32.0))
                        .color(palette.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("New page")
                                    .size(metrics::FONT_ROW)
                                    .color(Color32::WHITE),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(metrics::ROW_RADIUS)),
                        )
                        .clicked()
                    {
                        commands.push(Command::NewPage(None));
                    }
                });
            });
            ui.add_space(metrics::SPACE_6);
            ui.label(
                egui::RichText::new("Every page in this workspace")
                    .size(metrics::FONT_ROW)
                    .color(palette.muted),
            );
            ui.add_space(metrics::SPACE_22);

            ui.horizontal(|ui| {
                for tab in ["Recents", "Favorites", "Shared", "Private"] {
                    let active = view.library_tab == tab;
                    let btn = ui.add(
                        egui::Button::new(
                            egui::RichText::new(tab_label(tab))
                                .size(metrics::FONT_ROW)
                                .color(if active { palette.text } else { palette.muted }),
                        )
                        .fill(if active {
                            palette.selected
                        } else {
                            Color32::TRANSPARENT
                        })
                        .corner_radius(CornerRadius::same(metrics::ROW_RADIUS)),
                    );
                    if btn.clicked() {
                        commands.push(Command::SetLibraryTab(tab.to_string()));
                    }
                }
                ui.menu_button(
                    egui::RichText::new(i18n::t("more"))
                        .size(metrics::FONT_ROW)
                        .color(palette.muted),
                    |ui| {
                        for tab in [
                            "AI Meeting Notes",
                            "Agents",
                            "Templates",
                            "Archive",
                            "Trash",
                        ] {
                            if ui.button(tab_label(tab)).clicked() {
                                if tab == "Templates" {
                                    commands.push(Command::OpenTemplates);
                                } else {
                                    commands.push(Command::SetLibraryTab(tab.to_string()));
                                }
                                ui.close();
                            }
                        }
                    },
                );
            });
            ui.add_space(metrics::SECTION_GAP);

            let name_w = (full - metrics::LIBRARY_ROW_RESERVE) * 0.42;
            let created_w = (full - metrics::LIBRARY_ROW_RESERVE) * 0.24;
            let source_w = (full - metrics::LIBRARY_ROW_RESERVE) * 0.20;
            ui.horizontal(|ui| {
                header_cell(ui, name_w, &i18n::t("page_name"), palette);
                header_cell(ui, created_w, &i18n::t("created_by"), palette);
                header_cell(ui, source_w, &i18n::t("source"), palette);
                header_cell(
                    ui,
                    metrics::LIBRARY_EDITED_COLUMN,
                    &i18n::t("last_edited_time"),
                    palette,
                );
            });
            ui.separator();

            let pages = pages_for_view(&ws.pages, &view.library_tab, &view.library_shared);
            if pages.is_empty() {
                ui.add_space(metrics::SPACE_20);
                ui.label(
                    egui::RichText::new(i18n::t("no_pages"))
                        .size(metrics::FONT_ROW)
                        .color(palette.muted),
                );
            }
            for page in pages {
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(
                        full - metrics::LIBRARY_ROW_RESERVE,
                        metrics::LIBRARY_ROW_HEIGHT,
                    ),
                    Sense::click(),
                );
                if response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(metrics::ICON_RADIUS),
                        palette.hover,
                    );
                }
                draw_page(
                    ui.painter(),
                    Rect::from_min_size(
                        rect.min
                            + Vec2::new(
                                metrics::SPACE_8,
                                (metrics::LIBRARY_ROW_HEIGHT - metrics::ICON_SIZE) / 2.0,
                            ),
                        Vec2::splat(metrics::ICON_SIZE),
                    ),
                    palette.muted,
                );
                ui.painter().text(
                    rect.min
                        + Vec2::new(
                            metrics::LIBRARY_ICON_INSET_X,
                            metrics::LIBRARY_ROW_HEIGHT / 2.0,
                        ),
                    Align2::LEFT_CENTER,
                    &page.title,
                    FontId::proportional(metrics::FONT_ROW),
                    palette.text,
                );
                ui.painter().text(
                    rect.min
                        + Vec2::new(
                            name_w + metrics::LIBRARY_COLUMN_GAP,
                            metrics::LIBRARY_ROW_HEIGHT / 2.0,
                        ),
                    Align2::LEFT_CENTER,
                    &view.library_owner,
                    FontId::proportional(metrics::FONT_CAPTION),
                    palette.muted,
                );
                ui.painter().text(
                    rect.min
                        + Vec2::new(
                            name_w + created_w + metrics::LIBRARY_COLUMN_GAP,
                            metrics::LIBRARY_ROW_HEIGHT / 2.0,
                        ),
                    Align2::LEFT_CENTER,
                    &ws.name,
                    FontId::proportional(metrics::FONT_CAPTION),
                    palette.muted,
                );
                ui.painter().text(
                    rect.min
                        + Vec2::new(
                            name_w + created_w + source_w + metrics::LIBRARY_COLUMN_GAP,
                            metrics::LIBRARY_ROW_HEIGHT / 2.0,
                        ),
                    Align2::LEFT_CENTER,
                    format_timestamp(&page.updated_at, view.settings.time_format),
                    FontId::proportional(metrics::FONT_CAPTION),
                    palette.muted,
                );
                ui.painter().hline(
                    rect.x_range(),
                    rect.max.y,
                    Stroke::new(metrics::STROKE_HAIRLINE, palette.border),
                );
                if response.double_clicked() {
                    commands.push(Command::SelectPage(page.id.clone()));
                } else if response.clicked() {
                    commands.push(Command::OpenPeek(page.id.clone()));
                }
            }
        });
    });
}

fn render_peek_pane(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    pane_width: f32,
) {
    let Some(id) = view.peek_page.clone() else {
        return;
    };
    ui.add_space(metrics::SPACE_8);
    ui.horizontal(|ui| {
        if icon_button(ui, metrics::SPACE_24, palette, draw_arrow_right)
            .on_hover_text("Open full page")
            .clicked()
        {
            commands.push(Command::SetPeekMode(PeekMode::FullPage));
        }
        if icon_button(ui, metrics::SPACE_24, palette, draw_close)
            .on_hover_text("Close peek")
            .clicked()
        {
            commands.push(Command::ClosePeek);
        }
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, metrics::SPACE_24, palette, draw_star)
                .on_hover_text("Favorite")
                .clicked()
            {
                commands.push(Command::Sidebar(SidebarCmd::ToggleFavorite(id.clone())));
            }
            if icon_button(ui, metrics::SPACE_24, palette, draw_link)
                .on_hover_text("Copy link")
                .clicked()
            {
                commands.push(Command::CopyPageLink(id.clone()));
            }
            ui.menu_button(
                egui::RichText::new("Switch peek mode")
                    .size(metrics::FONT_CAPTION)
                    .color(palette.muted),
                |ui| {
                    for mode in [
                        PeekMode::Side,
                        PeekMode::Center,
                        PeekMode::FullPage,
                        PeekMode::NewTab,
                    ] {
                        if ui
                            .selectable_label(view.peek_mode == mode, mode.label())
                            .clicked()
                        {
                            commands.push(Command::SetPeekMode(mode));
                            ui.close();
                        }
                    }
                },
            );
        });
    });
    ui.separator();
    let mut peek_view = view.clone();
    peek_view.current_page = id;
    peek_view.peek_page = None;
    let width = (pane_width - 96.0).max(260.0);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(pane_width);
            super::content::render_page(ui, ws, &peek_view, width, 24.0, palette, commands);
        });
}

fn render_center_peek(
    ui: &mut egui::Ui,
    ws: &mut Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    egui::Window::new("Center peek")
        .id(egui::Id::unique("center_peek"))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .show(ui.ctx(), |ui| {
            ui.set_width(680.0);
            ui.set_height(620.0);
            render_peek_pane(ui, ws, view, palette, commands, 680.0);
        });
}
