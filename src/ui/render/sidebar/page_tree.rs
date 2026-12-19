//! Render page rows, tree expansion, and page actions.

use super::SidebarView;
use super::shortcuts::open_shortcut;
use super::shortcuts::shortcut_title;
use crate::i18n;
use crate::model::Workspace;
use crate::ui::commands::Command;
use crate::ui::commands::SidebarCmd;
use crate::ui::constants::FONT_ROW;
use crate::ui::constants::ICON_SIZE;
use crate::ui::constants::ROW_ICON_INSET;
use crate::ui::constants::ROW_RADIUS;
use crate::ui::constants::SIDEBAR_SHORTCUT_HEIGHT;
use crate::ui::constants::SPACE_2;
use crate::ui::constants::SPACE_4;
use crate::ui::constants::SPACE_8;
use crate::ui::constants::SPACE_12;
use crate::ui::constants::SPACE_22;
use crate::ui::constants::SPACE_24;
use crate::ui::constants::SPACE_34;
use crate::ui::constants::SPACE_46;
use crate::ui::icons::draw_chevron;
use crate::ui::icons::draw_ellipsis;
use crate::ui::icons::draw_plus;
use crate::ui::palette::Palette;
use crate::ui::sidebar_rows::TreeRow;
use egui::CornerRadius;
use egui::Pos2;
use egui::Rect;
use egui::Sense;
use egui::Vec2;

use crate::ui::widgets::{name_navigation_row, paint_navigation_label, paint_page_icon};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_tree(
    ui: &mut egui::Ui,
    ws: &Workspace,
    width: f32,
    view: &SidebarView<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
    limit: Option<usize>,
) {
    let private_rows: Vec<_> = {
        let mut shared_depth = None;
        view.tree_rows
            .iter()
            .filter(|row| {
                if shared_depth.is_some_and(|depth| row.depth <= depth) {
                    shared_depth = None;
                }
                if shared_depth.is_none() && view.library_shared.contains(&row.page_id) {
                    shared_depth = Some(row.depth);
                }
                shared_depth.is_none()
            })
            .take(limit.unwrap_or(usize::MAX))
            .collect()
    };
    let rows = private_rows.as_slice();
    let clip = ui.clip_rect();
    let row_height = SIDEBAR_SHORTCUT_HEIGHT;
    let mut index = 0;
    while index < rows.len() {
        let top = ui.cursor().top();
        if top + row_height < clip.top() {
            ui.allocate_space(Vec2::new(width, row_height));
            index += 1;
            continue;
        }
        if top > clip.bottom() {
            // Keep the scroll range correct without painting the rest.
            ui.allocate_space(Vec2::new(width, (rows.len() - index) as f32 * row_height));
            break;
        }
        let row = rows[index];
        if let Some(page) = ws.page(&row.page_id) {
            render_sidebar_page_row(
                ui,
                ws,
                page,
                PageRowKind::Tree(row),
                width,
                view,
                palette,
                commands,
            );
        }
        index += 1;
    }
}

pub(super) enum PageRowKind<'a> {
    Listed,
    Tree(&'a TreeRow),
    Shortcut(&'a crate::model::SidebarShortcut),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_sidebar_page_row(
    ui: &mut egui::Ui,
    ws: &Workspace,
    page: &crate::model::Page,
    kind: PageRowKind<'_>,
    width: f32,
    view: &SidebarView<'_>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::ui::widgets::{
        menu_popup, navigation_hint, paint_control_state, paint_focus_outline, popover_frame,
    };

    let tree = match kind {
        PageRowKind::Tree(row) => Some(row),
        _ => None,
    };
    let has_children = tree.is_some_and(|row| row.has_children)
        && ws.children(Some(&page.id)).iter().any(|child| {
            !child.archived && !child.trashed && !view.library_shared.contains(&child.id)
        });
    let title = match kind {
        PageRowKind::Shortcut(shortcut) => {
            std::borrow::Cow::Owned(shortcut_title(shortcut, ws, None))
        }
        _ => std::borrow::Cow::Borrowed(page.title.as_str()),
    };
    let (rect, row) =
        ui.allocate_exact_size(Vec2::new(width, SIDEBAR_SHORTCUT_HEIGHT), Sense::click());
    let pointed = ui.rect_contains_pointer(rect);
    if view.current_page == page.id && !view.library_open || pointed {
        let fill = if view.current_page == page.id && !view.library_open {
            palette.selected
        } else {
            palette.hover
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_RADIUS), fill);
    }
    let indent = (ROW_ICON_INSET + tree.map_or(0, |row| row.depth) as f32 * ICON_SIZE)
        .min((width - SPACE_46 - SPACE_24).max(ROW_ICON_INSET));
    let glyph = Rect::from_center_size(
        Pos2::new(rect.left() + indent + ICON_SIZE / 2.0, rect.center().y),
        Vec2::splat(ICON_SIZE),
    );
    if let Some(branch) = tree.filter(|_| has_children) {
        let disclosure = navigation_hint(
            ui.interact(
                glyph.expand(SPACE_2),
                row.id.with("disclosure"),
                Sense::click(),
            ),
            &crate::i18n::ui_text(if branch.open {
                "Collapse subpages"
            } else {
                "Expand subpages"
            }),
        );
        paint_control_state(ui, &disclosure, ROW_RADIUS, palette);
        draw_chevron(ui.painter(), glyph, branch.open, palette.muted);
        if disclosure.clicked() {
            commands.push(Command::Sidebar(SidebarCmd::ToggleExpand(page.id.clone())));
        }
    } else {
        paint_page_icon(ui.painter(), glyph, page, palette);
    }
    name_navigation_row(&row, &title);

    let button_rect = |offset: f32| {
        Rect::from_center_size(
            Pos2::new(rect.right() - offset, rect.center().y),
            Vec2::splat(SPACE_22),
        )
    };
    let more_rect = button_rect(SPACE_12);
    let plus_rect = button_rect(SPACE_34);
    let plus =
        (!page.locked).then(|| ui.interact(plus_rect, row.id.with("add_child"), Sense::click()));
    // Register the ellipsis while its popup is open so its anchor survives
    // moving the cursor away from the row into the popup.
    let more = ui.interact(more_rect, row.id.with("actions"), Sense::click());
    let menu_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&more));
    let shown = pointed
        || row.has_focus()
        || more.has_focus()
        || menu_open
        || plus.as_ref().is_some_and(egui::Response::has_focus);
    let trailing = if shown { SPACE_46 } else { SPACE_8 };
    paint_navigation_label(
        ui,
        Rect::from_min_max(
            Pos2::new(rect.left() + indent + SPACE_24, rect.top()),
            Pos2::new(rect.right() - trailing, rect.bottom()),
        ),
        &title,
        FONT_ROW,
        palette,
    );
    paint_focus_outline(ui, &row, CornerRadius::same(ROW_RADIUS), palette);
    if shown {
        let more = navigation_hint(more, &i18n::t("more"));
        paint_control_state(ui, &more, ROW_RADIUS, palette);
        draw_ellipsis(ui.painter(), more_rect.shrink(SPACE_4), palette.muted);
        menu_popup(&more, palette)
            .align(egui::RectAlign::RIGHT_START)
            .show(|ui| {
                sidebar_page_actions(ui, ws, page, palette, commands);
            });
    }
    if let Some(plus) = plus.filter(|_| shown) {
        let plus = navigation_hint(plus, &i18n::t("add_subpage"));
        paint_control_state(ui, &plus, ROW_RADIUS, palette);
        draw_plus(ui.painter(), plus_rect.shrink(SPACE_4), palette.muted);
        if plus.clicked() {
            commands.push(Command::BeginChildPage(page.id.clone()));
        }
    }
    egui::Popup::context_menu(&row)
        .frame(popover_frame(palette))
        .show(|ui| {
            sidebar_page_actions(ui, ws, page, palette, commands);
        });
    if row.clicked() {
        if ui.input(|input| input.modifiers.alt) {
            commands.push(Command::OpenShortcutPeek(
                page.id.clone(),
                crate::ui::commands::PeekMode::Side,
            ));
        } else if let PageRowKind::Shortcut(shortcut) = kind {
            open_shortcut(shortcut, None, ws, commands);
        } else {
            commands.push(Command::SelectPage(page.id.clone()));
        }
    }
}

fn sidebar_page_actions(
    ui: &mut egui::Ui,
    ws: &Workspace,
    page: &crate::model::Page,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::ui::commands::{NewTabChoice, PeekMode};
    use crate::ui::widgets::{menu_branch, menu_button, menu_heading, toggle_button};
    ui.set_width(crate::ui::constants::PAGE_ROW_MENU_WIDTH);
    menu_heading(ui, &page.title, palette);
    let id = &page.id;
    let favorite = i18n::t(if page.favorite {
        "remove_from_favorites"
    } else {
        "add_to_favorites"
    });
    if menu_button(ui, &favorite, "", palette).clicked() {
        commands.push(Command::Sidebar(SidebarCmd::ToggleFavorite(id.clone())));
        ui.close();
    }
    if toggle_button(
        ui,
        &i18n::t("available_offline"),
        page.available_offline,
        palette,
    )
    .clicked()
    {
        commands.push(Command::TogglePageOffline(id.clone()));
    }
    ui.separator();
    let mut actions = vec![(i18n::t("copy_link"), Command::CopyPageLink(id.clone()))];
    if !page.locked {
        actions.extend([
            (
                i18n::t("duplicate"),
                Command::DuplicateSidebarPage(id.clone()),
            ),
            (i18n::t("rename_page"), Command::BeginRenamePage(id.clone())),
        ]);
    }
    for (label, command) in actions {
        if menu_button(ui, &label, "", palette).clicked() {
            commands.push(command);
            ui.close();
        }
    }
    if !page.locked {
        menu_branch(
            ui,
            &i18n::t("move_to"),
            egui::RectAlign::RIGHT_START,
            palette,
            |ui| {
                crate::ui::dialogs::render_move_destinations(ui, ws, page, palette, commands);
            },
        );
        if menu_button(ui, &i18n::t("move_to_trash"), "", palette).clicked() {
            commands.push(Command::DeletePage(id.clone()));
            ui.close();
        }
    }
    ui.separator();
    for (label, command) in [
        (
            "Open in new tab",
            Command::ActivateNewTab(NewTabChoice::Page(id.clone())),
        ),
        (
            "Open in side peek",
            Command::OpenShortcutPeek(id.clone(), PeekMode::Side),
        ),
    ] {
        if menu_button(ui, &i18n::ui_text(label), "", palette).clicked() {
            commands.push(command);
            ui.close();
        }
    }
}
