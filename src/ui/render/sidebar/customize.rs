//! Render the sidebar layout editor and its item controls.

use super::drag_drop::SidebarDrag;
use super::drag_drop::SidebarDropKind;
use super::drag_drop::SidebarDropTarget;
use super::drag_drop::nearest_drop_target;
use super::drag_drop::record_drop_target;
use super::shortcuts::NavShortcut;
use super::shortcuts::is_shortcut_group;
use super::shortcuts::shortcut_title;
use crate::model::SidebarLayout;
use crate::model::Workspace;
use crate::ui::commands::Command;
use crate::ui::commands::SidebarCmd;
use crate::ui::commands::SidebarMenu;
use crate::ui::constants::FONT_ROW;
use crate::ui::constants::ICON_SIZE;
use crate::ui::constants::ROW_HEIGHT;
use crate::ui::constants::ROW_RADIUS;
use crate::ui::constants::SPACE_4;
use crate::ui::constants::SPACE_8;
use crate::ui::constants::SPACE_10;
use crate::ui::constants::SPACE_12;
use crate::ui::constants::SPACE_18;
use crate::ui::constants::SPACE_22;
use crate::ui::constants::SPACE_40;
use crate::ui::constants::SPACE_46;
use crate::ui::constants::STROKE_EMPHASIS;
use crate::ui::icons::draw_close;
use crate::ui::icons::draw_dots;
use crate::ui::icons::draw_page;
use crate::ui::icons::draw_plus;
use crate::ui::icons::draw_settings;
use crate::ui::palette::Palette;
use egui::Align2;
use egui::Color32;
use egui::CornerRadius;
use egui::FontId;
use egui::Pos2;
use egui::Rect;
use egui::Sense;
use egui::Stroke;
use egui::Vec2;

/// A row in customize-sidebar mode: drag handle, glyph, label.
fn customize_row(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    selected: bool,
    palette: &Palette,
    draw: fn(&egui::Painter, Rect, Color32),
) -> egui::Response {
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
    draw_dots(
        ui.painter(),
        Rect::from_min_size(
            rect.min + Vec2::new(SPACE_4, SPACE_10),
            Vec2::splat(SPACE_12),
        ),
        palette.muted,
    );
    draw(
        ui.painter(),
        Rect::from_min_size(
            rect.min + Vec2::new(SPACE_22, SPACE_8),
            Vec2::splat(ICON_SIZE),
        ),
        palette.muted,
    );
    ui.painter().text(
        rect.min + Vec2::new(SPACE_46, ROW_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FONT_ROW),
        palette.text,
    );
    response
}

/// A customize-mode row with the settings and exclude actions on hover.
#[allow(clippy::too_many_arguments)]
fn customize_row_actions(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    selected: bool,
    palette: &Palette,
    draw: fn(&egui::Painter, Rect, Color32),
    section: &str,
    shortcut: Option<&str>,
    commands: &mut Vec<Command>,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click_and_drag());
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
    draw_dots(
        ui.painter(),
        Rect::from_min_size(
            rect.min + Vec2::new(SPACE_4, SPACE_10),
            Vec2::splat(SPACE_12),
        ),
        palette.muted,
    );
    draw(
        ui.painter(),
        Rect::from_min_size(
            rect.min + Vec2::new(SPACE_22, SPACE_8),
            Vec2::splat(ICON_SIZE),
        ),
        palette.muted,
    );
    ui.painter().text(
        rect.min + Vec2::new(SPACE_46, ROW_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(FONT_ROW),
        palette.text,
    );
    let gear = Rect::from_center_size(
        Pos2::new(rect.right() - SPACE_40, rect.center().y),
        Vec2::splat(SPACE_18),
    );
    let exclude = Rect::from_center_size(
        Pos2::new(rect.right() - SPACE_18, rect.center().y),
        Vec2::splat(SPACE_18),
    );
    let gear_resp = ui.interact(
        gear,
        ui.scope_id().with(("sidebar_gear", section, shortcut)),
        Sense::click(),
    );
    let exclude_resp = ui.interact(
        exclude,
        ui.scope_id().with(("sidebar_exclude", section, shortcut)),
        Sense::click(),
    );
    draw_settings(ui.painter(), gear, palette.muted);
    draw_close(ui.painter(), exclude, palette.muted);
    if gear_resp.clicked() {
        ui.data_mut(|data| data.insert_temp(egui::Id::unique("sidebar_row_anchor"), gear));
        commands.push(Command::OpenSidebarMenu(SidebarMenu::RowSettings {
            section: section.to_string(),
            shortcut: shortcut.map(str::to_string),
        }));
    }
    if exclude_resp.clicked() {
        if let Some(shortcut) = shortcut {
            if section == "favorites" {
                commands.push(Command::Sidebar(SidebarCmd::ToggleFavorite(
                    shortcut.to_string(),
                )));
            } else {
                commands.push(Command::RemoveSidebarShortcut(
                    section.to_string(),
                    shortcut.to_string(),
                ));
            }
        } else if let Some(nav) = section.strip_prefix("nav:") {
            commands.push(Command::Sidebar(SidebarCmd::ToggleNav(nav.to_string())));
        } else {
            commands.push(Command::RemoveSidebarSection(section.to_string()));
        }
    }
    response
}

pub(super) fn open_sidebar_menu(
    ui: &egui::Ui,
    rect: Rect,
    menu: SidebarMenu,
    commands: &mut Vec<Command>,
) {
    ui.data_mut(|data| data.insert_temp(egui::Id::unique("sidebar_row_anchor"), rect));
    commands.push(Command::OpenSidebarMenu(menu));
}

pub(in crate::ui) fn render_sidebar_customize(
    ui: &mut egui::Ui,
    ws: &Workspace,
    layout: &SidebarLayout,
    palette: &Palette,
    commands: &mut Vec<Command>,
    width: f32,
) {
    // Edit mode: every row has a handle, settings and exclude
    // actions; sections and shortcuts can be reordered by dragging
    // (spec-062).
    let drag_id = ui.scope_id().with("sidebar_drag");
    let targets_id = ui.scope_id().with("sidebar_drop_targets");
    ui.ctx().data_mut(|data| {
        data.insert_temp(targets_id, Vec::<SidebarDropTarget>::new());
    });
    let active_sections = || {
        layout
            .sections
            .iter()
            .enumerate()
            .filter(|(_, section)| section.tab == layout.active_tab)
    };
    for (_, section) in active_sections() {
        for (index, shortcut) in section.shortcuts.iter().enumerate() {
            let nav = shortcut
                .page_id
                .strip_prefix("nav:")
                .and_then(NavShortcut::from_id);
            let label = shortcut_title(shortcut, ws, nav);
            let row = customize_row_actions(
                ui,
                width,
                &label,
                false,
                palette,
                nav.map_or(draw_page, NavShortcut::draw),
                &section.id,
                Some(&shortcut.id),
                commands,
            );
            if row.drag_started() {
                ui.data_mut(|data| {
                    data.insert_temp(
                        drag_id,
                        SidebarDrag::Shortcut {
                            section: section.id.clone(),
                            shortcut: shortcut.id.clone(),
                        },
                    )
                });
            }
            record_drop_target(
                ui,
                targets_id,
                row.rect,
                SidebarDropKind::Shortcut {
                    section: section.id.clone(),
                    shortcut: shortcut.id.clone(),
                    index,
                },
            );
        }
    }
    let add = customize_row(
        ui,
        width,
        &crate::i18n::ui_text("Add shortcut"),
        false,
        palette,
        draw_plus,
    );
    if add.clicked() {
        open_sidebar_menu(ui, add.rect, SidebarMenu::Shortcut, commands);
    }
    ui.add_space(SPACE_4);
    ui.separator();
    ui.add_space(SPACE_4);
    for (index, section) in active_sections().filter(|(_, section)| !is_shortcut_group(section)) {
        let title = if section.hidden {
            format!("{} (hidden)", section.title)
        } else {
            section.title.clone()
        };
        let header = customize_row_actions(
            ui,
            width,
            &title,
            false,
            palette,
            draw_page,
            &section.id,
            None,
            commands,
        );
        if header.drag_started() {
            ui.data_mut(|data| data.insert_temp(drag_id, SidebarDrag::Section(section.id.clone())));
        }
        record_drop_target(
            ui,
            targets_id,
            header.rect,
            SidebarDropKind::Section { index },
        );
    }
    let add = customize_row(
        ui,
        width,
        &crate::i18n::ui_text("Add section"),
        false,
        palette,
        draw_plus,
    );
    if add.clicked() {
        open_sidebar_menu(ui, add.rect, SidebarMenu::Section, commands);
    }

    let drag = ui.ctx().data(|data| data.get_temp::<SidebarDrag>(drag_id));
    if let Some(drag) = drag {
        let pointer = ui.ctx().input(|input| input.pointer.latest_pos());
        let targets = ui.ctx().data(|data| {
            data.get_temp::<Vec<SidebarDropTarget>>(targets_id)
                .unwrap_or_default()
        });
        if ui.ctx().input(|input| input.pointer.any_released()) {
            if let Some(pos) = pointer
                && let Some(target) = nearest_drop_target(&targets, pos, &drag)
            {
                match (&drag, &target.kind) {
                    (SidebarDrag::Section(id), SidebarDropKind::Section { index, .. }) => {
                        commands.push(Command::Sidebar(SidebarCmd::MoveSection(
                            id.clone(),
                            *index,
                        )));
                    }
                    (
                        SidebarDrag::Shortcut { section, shortcut },
                        SidebarDropKind::Shortcut {
                            section: to,
                            shortcut: target_shortcut,
                            index,
                        },
                    ) if shortcut != target_shortcut => {
                        commands.push(Command::Sidebar(SidebarCmd::MoveShortcut(
                            section.clone(),
                            shortcut.clone(),
                            to.clone(),
                            Some(*index),
                        )));
                    }
                    _ => {}
                }
            }
            ui.ctx()
                .data_mut(|data| data.remove::<SidebarDrag>(drag_id));
        } else if let Some(pos) = pointer
            && let Some(target) = nearest_drop_target(&targets, pos, &drag)
        {
            ui.painter().rect_stroke(
                target.rect,
                CornerRadius::same(ROW_RADIUS),
                Stroke::new(STROKE_EMPHASIS, palette.accent),
                egui::StrokeKind::Inside,
            );
        }
    }
}
