//! Render regular sidebar shortcuts and workspace sections.

use super::page_tree::PageRowKind;
use super::page_tree::render_sidebar_page_row;
use super::page_tree::render_tree;
use super::shortcuts::NavShortcut;
use super::shortcuts::is_shortcut_group;
use super::shortcuts::open_shortcut;
use super::shortcuts::shortcut_title;
use crate::i18n;
use crate::model::SidebarSectionSource;
use crate::model::Workspace;
use crate::ui::commands::Command;
use crate::ui::constants::FONT_ROW;
use crate::ui::constants::ICON_SIZE;
use crate::ui::constants::ROW_HEIGHT;
use crate::ui::constants::ROW_ICON_INSET;
use crate::ui::constants::ROW_LABEL_INSET;
use crate::ui::constants::ROW_RADIUS;
use crate::ui::constants::SECTION_GAP;
use crate::ui::constants::SIDEBAR_SHORTCUT_HEIGHT;
use crate::ui::constants::SPACE_6;
use crate::ui::constants::SPACE_8;
use crate::ui::constants::SPACE_14;
use crate::ui::icons::draw_library;
use crate::ui::icons::draw_settings;
use crate::ui::palette::Palette;
use crate::ui::view::ViewState;
use crate::ui::widgets::section_label;
use egui::Align2;
use egui::Color32;
use egui::CornerRadius;
use egui::FontId;
use egui::Rect;
use egui::Sense;
use egui::Vec2;

/// Allocate a sidebar row and paint its hover / selection background.
/// Shared by the labelled rows and the page-icon rows (DRY).
fn nav_row_rect(
    ui: &mut egui::Ui,
    width: f32,
    selected: bool,
    palette: &Palette,
) -> (Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click());
    let fill = if selected {
        palette.selected
    } else if response.hovered() {
        palette.hover
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_RADIUS), fill);
    }
    (rect, response)
}

/// A full-width sidebar row with an icon and a label.
fn nav_row(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    selected: bool,
    palette: &Palette,
    draw: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, response) = nav_row_rect(ui, width, selected, palette);
    let icon_rect = Rect::from_min_size(
        rect.min + Vec2::new(ROW_ICON_INSET, SPACE_8),
        Vec2::splat(ICON_SIZE),
    );
    draw(ui.painter(), icon_rect, palette.muted);
    ui.painter().text(
        rect.min + Vec2::new(ROW_LABEL_INSET, ROW_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FONT_ROW),
        palette.text,
    );
    response
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_sidebar_default(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    width: f32,
) {
    let legacy_home =
        view.sidebar_layout.active_tab == "workspace" && !view.sidebar_layout.shortcuts_initialized;
    if legacy_home
        && nav_row(
            ui,
            width,
            &i18n::t("library"),
            view.library_open,
            palette,
            draw_library,
        )
        .clicked()
    {
        commands.push(Command::OpenLibrary);
    }
    if legacy_home
        && nav_row(
            ui,
            width,
            &i18n::t("settings"),
            false,
            palette,
            draw_settings,
        )
        .clicked()
    {
        commands.push(Command::OpenSettings);
    }

    for section in view
        .sidebar_layout
        .visible_sections()
        .filter(|section| is_shortcut_group(section))
        .chain(
            view.sidebar_layout
                .visible_sections()
                .filter(|section| !is_shortcut_group(section)),
        )
    {
        match section.source {
            SidebarSectionSource::Favorites | SidebarSectionSource::Shared => {
                ui.add_space(SECTION_GAP);
                let (heading, empty) = if section.source == SidebarSectionSource::Favorites {
                    ("favorites", Some("no_favorites"))
                } else {
                    ("shared", None)
                };
                section_label(ui, &i18n::t(heading), palette);
                let pages: Vec<_> = if section.source == SidebarSectionSource::Favorites {
                    ws.favorites()
                } else {
                    ws.pages
                        .iter()
                        .filter(|page| {
                            !page.archived
                                && !page.trashed
                                && view.library_shared.contains(&page.id)
                        })
                        .collect()
                };
                if pages.is_empty()
                    && let Some(empty) = empty
                {
                    section_label(ui, &i18n::t(empty), palette);
                }
                for page in pages
                    .into_iter()
                    .take(section.entry_limit.unwrap_or(usize::MAX))
                {
                    render_sidebar_page_row(
                        ui,
                        ws,
                        page,
                        PageRowKind::Listed,
                        width,
                        view,
                        palette,
                        commands,
                    );
                }
            }
            SidebarSectionSource::Private => {
                ui.add_space(SECTION_GAP);
                section_label(ui, &i18n::t("private"), palette);
                render_tree(ui, ws, width, view, palette, commands, section.entry_limit);
            }
            SidebarSectionSource::Custom => {
                ui.add_space(SECTION_GAP);
                let title = if section.title.trim().is_empty() {
                    "Shortcuts"
                } else {
                    &section.title
                };
                if !is_shortcut_group(section) {
                    section_label(ui, title, palette);
                }
                for shortcut in section
                    .shortcuts
                    .iter()
                    .filter(|shortcut| {
                        !shortcut.hidden
                            && ws
                                .page(&shortcut.page_id)
                                .is_none_or(|page| !page.archived && !page.trashed)
                    })
                    .take(section.entry_limit.unwrap_or(usize::MAX))
                {
                    let nav = shortcut
                        .page_id
                        .strip_prefix("nav:")
                        .and_then(NavShortcut::from_id);
                    if nav.is_none()
                        && let Some(page) = ws.page(&shortcut.page_id)
                    {
                        render_sidebar_page_row(
                            ui,
                            ws,
                            page,
                            PageRowKind::Shortcut(shortcut),
                            width,
                            view,
                            palette,
                            commands,
                        );
                        continue;
                    }
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(width, SIDEBAR_SHORTCUT_HEIGHT),
                        Sense::click(),
                    );
                    let selected = nav.is_some_and(|nav| nav.selected(view));
                    if selected {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(ROW_RADIUS),
                            palette.selected,
                        );
                    } else if response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(ROW_RADIUS),
                            palette.hover,
                        );
                    }
                    if let Some(nav) = nav {
                        nav.draw()(
                            ui.painter(),
                            Rect::from_min_size(
                                rect.min + Vec2::new(ROW_ICON_INSET, SPACE_6),
                                Vec2::splat(ICON_SIZE),
                            ),
                            palette.muted,
                        );
                        ui.painter().text(
                            rect.min + Vec2::new(ROW_LABEL_INSET, SPACE_14),
                            Align2::LEFT_CENTER,
                            shortcut_title(shortcut, ws, Some(nav)),
                            FontId::proportional(FONT_ROW),
                            palette.text,
                        );
                        if response.clicked() {
                            open_shortcut(shortcut, Some(nav), ws, commands);
                        }
                    } else {
                        ui.painter().text(
                            rect.min + Vec2::new(ROW_LABEL_INSET, SPACE_14),
                            Align2::LEFT_CENTER,
                            &shortcut.label,
                            FontId::proportional(FONT_ROW),
                            palette.text,
                        );
                    }
                }
            }
        }
    }
}
