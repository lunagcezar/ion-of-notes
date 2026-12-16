//! Sidebar: search box, Library/Settings/Inbox rows, favorites, page tree and
//! the fixed bottom account / invite / customize group.

use crate::i18n;
use crate::model::{SidebarLayout, SidebarSectionSource, SidebarTab, Workspace};
use crate::ui::commands::SearchCommand;
use egui::{Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Sense, Stroke, Vec2};

use crate::ui::constants::{
    FONT_CAPTION, FONT_ROW, ICON_SIZE, ROW_HEIGHT, ROW_ICON_INSET, ROW_LABEL_INSET, ROW_RADIUS,
    SECTION_GAP, SIDEBAR_ACCOUNT_ACTIONS_WIDTH, SIDEBAR_ACCOUNT_HEIGHT, SIDEBAR_BOTTOM_RESERVE,
    SIDEBAR_CONTENT_PADDING, SIDEBAR_CUSTOMIZE_HEIGHT, SIDEBAR_DONE_HEIGHT, SIDEBAR_INVITE_GAP,
    SIDEBAR_MIN_SCROLL_HEIGHT, SIDEBAR_SEARCH_HEIGHT, SIDEBAR_SHORTCUT_HEIGHT, SPACE_2, SPACE_4,
    SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_14, SPACE_18, SPACE_22, SPACE_24, SPACE_28,
    SPACE_34, SPACE_38, SPACE_40, SPACE_44, SPACE_46, SPACE_64, STROKE_EMPHASIS, STROKE_HAIRLINE,
};

use super::super::commands::{Command, SidebarCmd, SidebarMenu};
use super::super::icons::{
    draw_chevron, draw_close, draw_dots, draw_ellipsis, draw_glyph_centered, draw_grid, draw_help,
    draw_inbox, draw_library, draw_page, draw_page_icon, draw_page_state, draw_person, draw_plus,
    draw_search, draw_settings, draw_sliders, page_icon_letter,
};
use super::super::palette::Palette;
use super::super::sidebar_rows::TreeRow;
use super::super::view::ViewState;
use super::super::widgets::{ButtonStyle, action_button, section_label, tab_strip};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::{ICON_ADD, ICON_CLOCK_LOADER_10, ICON_HOME};

/// One draggable item in customize-sidebar mode.
#[derive(Clone)]
enum SidebarDrag {
    Section(String),
    Shortcut { section: String, shortcut: String },
}

fn is_shortcut_group(section: &crate::model::SidebarSection) -> bool {
    section.source == SidebarSectionSource::Custom
        && section.id == format!("shortcuts-{}", section.tab)
}

fn shortcut_title(
    shortcut: &crate::model::SidebarShortcut,
    ws: &Workspace,
    nav: Option<NavShortcut>,
) -> String {
    if let Some(panel) = &shortcut.settings_panel {
        return panel.clone();
    }
    if let Some(nav) = nav {
        return nav.label();
    }
    ws.page(&shortcut.page_id)
        .map_or_else(|| shortcut.label.clone(), |page| page.title.clone())
}

fn open_shortcut(
    shortcut: &crate::model::SidebarShortcut,
    nav: Option<NavShortcut>,
    ws: &Workspace,
    commands: &mut Vec<Command>,
) {
    if let Some(nav) = nav {
        if let Some(command) = nav.command(ws) {
            commands.push(command);
            if let Some(panel) = &shortcut.settings_panel {
                commands.push(Command::SetSettingsPage(panel.clone()));
            }
        }
        return;
    }
    let id = shortcut.page_id.clone();
    match shortcut.open_in {
        crate::model::ShortcutOpen::FullPage => commands.push(Command::SelectPage(id)),
        crate::model::ShortcutOpen::SidePeek => commands.push(Command::OpenShortcutPeek(
            id,
            super::super::commands::PeekMode::Side,
        )),
        crate::model::ShortcutOpen::CenterPeek => commands.push(Command::OpenShortcutPeek(
            id,
            super::super::commands::PeekMode::Center,
        )),
    }
}

/// One drop candidate recorded while the customize list is laid out.
#[derive(Clone)]
struct SidebarDropTarget {
    rect: Rect,
    kind: SidebarDropKind,
}

#[derive(Clone)]
enum SidebarDropKind {
    Section {
        index: usize,
    },
    Shortcut {
        section: String,
        shortcut: String,
        index: usize,
    },
}

/// The `nav:` targets that can live inside a custom sidebar section. They are
/// not pages, so they carry their own glyph and action (spec-062).
#[derive(Clone, Copy)]
enum NavShortcut {
    Library,
    Settings,
    Inbox,
    Home,
}

impl NavShortcut {
    fn from_id(id: &str) -> Option<Self> {
        match id {
            "library" => Some(Self::Library),
            "settings" => Some(Self::Settings),
            "inbox" => Some(Self::Inbox),
            "home" => Some(Self::Home),
            _ => None,
        }
    }

    fn label(self) -> String {
        match self {
            Self::Library => i18n::t("library"),
            Self::Settings => i18n::t("settings"),
            Self::Inbox => i18n::t("inbox"),
            Self::Home => "Home".to_string(),
        }
    }

    fn draw(self) -> fn(&egui::Painter, Rect, Color32) {
        match self {
            Self::Library => draw_library,
            Self::Settings => draw_settings,
            Self::Inbox => draw_inbox,
            Self::Home => draw_page,
        }
    }

    fn selected(self, view: &ViewState) -> bool {
        match self {
            Self::Library => view.library_open,
            Self::Settings => view.settings.open,
            Self::Inbox => view.inbox_open,
            Self::Home => false,
        }
    }

    fn command(self, ws: &Workspace) -> Option<Command> {
        match self {
            Self::Library => Some(Command::OpenLibrary),
            Self::Settings => Some(Command::OpenSettings),
            Self::Inbox => Some(Command::OpenInbox),
            Self::Home => ws
                .pages
                .iter()
                .find(|page| page.title == "Home")
                .or_else(|| ws.pages.first())
                .map(|page| Command::SelectPage(page.id.clone())),
        }
    }
}

/// The closest drop candidate for the item being dragged.
fn nearest_drop_target<'a>(
    targets: &'a [SidebarDropTarget],
    pos: Pos2,
    drag: &SidebarDrag,
) -> Option<&'a SidebarDropTarget> {
    targets
        .iter()
        .filter(|target| {
            matches!(
                (drag, &target.kind),
                (SidebarDrag::Section(_), SidebarDropKind::Section { .. })
                    | (
                        SidebarDrag::Shortcut { .. },
                        SidebarDropKind::Shortcut { .. }
                    )
            )
        })
        .min_by(|a, b| {
            let da = rect_distance(a.rect, pos);
            let db = rect_distance(b.rect, pos);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .filter(|target| rect_distance(target.rect, pos) <= SPACE_64)
}

fn rect_distance(rect: Rect, pos: Pos2) -> f32 {
    let clamped = Pos2::new(
        pos.x.clamp(rect.left(), rect.right()),
        pos.y.clamp(rect.top(), rect.bottom()),
    );
    clamped.distance(pos)
}

fn record_drop_target(ui: &egui::Ui, id: egui::Id, rect: Rect, kind: SidebarDropKind) {
    ui.ctx().data_mut(|data| {
        let mut targets = data
            .get_temp::<Vec<SidebarDropTarget>>(id)
            .unwrap_or_default();
        targets.push(SidebarDropTarget { rect, kind });
        data.insert_temp(id, targets);
    });
}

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

// ---- Sidebar --------------------------------------------------------------

pub(crate) fn render_sidebar(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let _span = tracing::trace_span!("ui.render_sidebar").entered();
    let width = ui.available_width();
    ui.add_space(SIDEBAR_CONTENT_PADDING);

    // Search box with the Ctrl+K hint.
    let (rect, search_resp) =
        ui.allocate_exact_size(Vec2::new(width, SIDEBAR_SEARCH_HEIGHT), Sense::click());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(ROW_RADIUS), palette.hover);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(ROW_RADIUS),
        Stroke::new(STROKE_HAIRLINE, palette.border),
        egui::StrokeKind::Inside,
    );
    draw_search(
        ui.painter(),
        Rect::from_min_size(
            rect.min + Vec2::new(SPACE_10, (SIDEBAR_SEARCH_HEIGHT - ICON_SIZE) / 2.0),
            Vec2::splat(ICON_SIZE),
        ),
        palette.muted,
    );
    ui.painter().text(
        rect.min + Vec2::new(SPACE_34, SIDEBAR_SEARCH_HEIGHT / 2.0),
        Align2::LEFT_CENTER,
        i18n::t("search_or_ask"),
        FontId::proportional(FONT_ROW),
        palette.muted,
    );
    ui.painter().text(
        rect.max + Vec2::new(-SPACE_10, -SIDEBAR_SEARCH_HEIGHT / 2.0),
        Align2::RIGHT_CENTER,
        "Ctrl+K",
        FontId::proportional(FONT_CAPTION),
        palette.muted,
    );
    if search_resp.clicked() {
        commands.push(Command::Search(SearchCommand::OpenSearch));
    }

    ui.add_space(SIDEBAR_CONTENT_PADDING);

    // The page list scrolls when it grows beyond the space left above the
    // fixed bottom group (spec-013: sidebar overflow).
    let bottom_reserve = SIDEBAR_BOTTOM_RESERVE;
    let scroll_height = (ui.available_height() - bottom_reserve).max(SIDEBAR_MIN_SCROLL_HEIGHT);
    crate::ui::autoscroll::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(scroll_height)
        .show(ui, |ui| {
            ui.set_width(width);
            let customize = view.sidebar_customize && !view.settings.open;
            render_sidebar_tabs(ui, &view.sidebar_layout, customize, palette, commands);
            ui.add_space(SPACE_8);
            if customize {
                render_sidebar_customize(ui, ws, &view.sidebar_layout, palette, commands, width);
            } else {
                render_sidebar_default(ui, ws, view, palette, commands, width);
            }
        });

    // Bottom group: anchored to the bottom of the sidebar.
    render_sidebar_bottom(ui, ws, view, palette, commands, width);
}

pub(in crate::ui) fn sidebar_tab_icon(tab: &SidebarTab) -> MaterialIcon {
    if tab.id == "workspace" {
        return ICON_HOME;
    }
    tab.icon
        .as_deref()
        .and_then(|icon| icon.strip_prefix("icon:"))
        .and_then(|name| {
            crate::ui::icon_catalog::ICONS
                .iter()
                .find(|entry| entry.name == name)
        })
        .map_or(ICON_CLOCK_LOADER_10, |entry| entry.icon)
}

/// Shared Material icon picker for preset and personal tab metadata.
pub(in crate::ui) fn sidebar_icon_picker(
    ui: &mut egui::Ui,
    tab: &SidebarTab,
    palette: &Palette,
) -> Option<Option<String>> {
    use crate::ui::widgets::{input_field, menu_popup, select_option};
    let icon = action_button(
        ui,
        "",
        ButtonStyle::Small,
        Some(sidebar_tab_icon(tab)),
        palette,
    )
    .on_hover_text(i18n::ui_text("Choose tab icon"));
    if tab.id == "workspace" {
        return None;
    }
    menu_popup(&icon, palette)
        .show(|ui| {
            ui.set_width(crate::ui::constants::WORKSPACE_EMOJI_PICKER_WIDTH);
            let id = ui.scope_id().with("tab_icon_filter");
            let mut query: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
            if input_field(
                ui,
                &mut query,
                &i18n::ui_text("Filter icons..."),
                ui.available_width(),
                true,
                128,
                palette,
            )
            .changed()
            {
                ui.data_mut(|data| data.insert_temp(id, query.clone()));
            }
            if let Some(icon) = crate::ui::icon_picker::icon_grid(
                ui,
                &query,
                tab.icon.as_deref().unwrap_or_default(),
                palette,
                220.0,
            ) {
                ui.close();
                return Some(Some(icon));
            }
            if tab.icon.is_some() && select_option(ui, &i18n::ui_text("Reset icon"), false, palette)
            {
                return Some(None);
            }
            None
        })
        .and_then(|popup| popup.inner)
}

fn render_sidebar_tabs(
    ui: &mut egui::Ui,
    layout: &SidebarLayout,
    customize: bool,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    tab_strip(ui, |ui| {
        for (index, tab) in layout.tabs.iter().enumerate() {
            let active = tab.id == layout.active_tab;
            let label = i18n::ui_text(&tab.title);
            let id = ui.scope_id().with(("sidebar_tab", &tab.id));
            // A fully collapsed tab keeps its icon and tooltip interactive.
            let width_fraction = ui.ctx().animate_bool_with_time(id, active, 0.15);
            let response = crate::ui::widgets::animated_icon_tab(
                ui,
                &label,
                active,
                sidebar_tab_icon(tab),
                width_fraction,
                palette,
            );
            let tooltip = if index < 9 {
                format!("{label} · Alt+{}", index + 1)
            } else {
                label
            };
            let response = response.on_hover_text(tooltip);
            if response.clicked() {
                if active {
                    open_sidebar_menu(
                        ui,
                        response.rect,
                        SidebarMenu::Tab(tab.id.clone()),
                        commands,
                    );
                } else {
                    commands.push(Command::CloseSidebarMenu);
                    commands.push(Command::Sidebar(SidebarCmd::SwitchTab(tab.id.clone())));
                }
            }
        }
        if customize {
            let add = action_button(ui, "", ButtonStyle::Small, Some(ICON_ADD), palette)
                .on_hover_text(i18n::ui_text("Add tab"));
            if add.clicked() {
                open_sidebar_menu(ui, add.rect, SidebarMenu::AddTab, commands);
            }
        }
    });
}

fn open_sidebar_menu(ui: &egui::Ui, rect: Rect, menu: SidebarMenu, commands: &mut Vec<Command>) {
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
    let add = customize_row(ui, width, "Add shortcut", false, palette, draw_plus);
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
    let add = customize_row(ui, width, "Add section", false, palette, draw_plus);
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

#[allow(clippy::too_many_arguments)]
fn render_sidebar_default(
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

#[allow(clippy::too_many_arguments)]
fn render_sidebar_bottom(
    ui: &mut egui::Ui,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
    width: f32,
) {
    ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
        // Account row: the workspace switcher button is its own hit target;
        // Help and the four-point control sit outside its hover area.
        let (row, _) =
            ui.allocate_exact_size(Vec2::new(width, SIDEBAR_ACCOUNT_HEIGHT), Sense::hover());
        let account_rect = Rect::from_min_max(
            row.min,
            Pos2::new(row.right() - SIDEBAR_ACCOUNT_ACTIONS_WIDTH, row.bottom()),
        );
        let help_rect = Rect::from_center_size(
            Pos2::new(row.right() - SPACE_38, row.center().y),
            Vec2::splat(SPACE_22),
        );
        let grid_rect = Rect::from_center_size(
            Pos2::new(row.right() - SPACE_14, row.center().y),
            Vec2::splat(SPACE_22),
        );
        let account = ui.interact(
            account_rect,
            ui.scope_id().with("workspace_switcher"),
            Sense::click(),
        );
        let help = ui.interact(
            help_rect,
            ui.scope_id().with("sidebar_help"),
            Sense::click(),
        );
        let grid = ui.interact(
            grid_rect,
            ui.scope_id().with("sidebar_grid"),
            Sense::click(),
        );
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("sidebar_account_rect"), account_rect);
            data.insert_temp(egui::Id::unique("sidebar_grid_rect"), grid_rect);
        });
        if account.hovered() || view.workspace_menu_open {
            ui.painter()
                .rect_filled(account_rect, CornerRadius::same(ROW_RADIUS), palette.hover);
        }
        if help.hovered() {
            ui.painter()
                .rect_filled(help_rect, CornerRadius::same(4), palette.hover);
        }
        if grid.hovered() {
            ui.painter()
                .rect_filled(grid_rect, CornerRadius::same(4), palette.hover);
        }
        ui.painter().circle_filled(
            row.min + Vec2::new(SPACE_22, SIDEBAR_ACCOUNT_HEIGHT / 2.0),
            SPACE_14,
            palette.accent,
        );
        draw_glyph_centered(
            ui.painter(),
            Rect::from_center_size(
                row.min + Vec2::new(SPACE_22, SIDEBAR_ACCOUNT_HEIGHT / 2.0),
                Vec2::splat(SPACE_28),
            ),
            "N",
            FONT_CAPTION,
            Color32::WHITE,
        );
        ui.painter().text(
            row.min + Vec2::new(SPACE_44, SIDEBAR_ACCOUNT_HEIGHT / 2.0),
            Align2::LEFT_CENTER,
            i18n::t("local_workspace"),
            FontId::proportional(FONT_ROW),
            palette.text,
        );
        draw_chevron(
            ui.painter(),
            Rect::from_min_size(
                Pos2::new(account_rect.right() - SPACE_24, row.min.y + SPACE_12),
                Vec2::splat(ICON_SIZE),
            ),
            view.workspace_menu_open,
            palette.muted,
        );
        draw_help(
            ui.painter(),
            Rect::from_center_size(help_rect.center(), Vec2::splat(ICON_SIZE)),
            if help.hovered() {
                palette.text
            } else {
                palette.muted
            },
        );
        draw_grid(
            ui.painter(),
            Rect::from_center_size(grid_rect.center(), Vec2::splat(ICON_SIZE)),
            if grid.hovered() {
                palette.text
            } else {
                palette.muted
            },
        );
        if account.clicked() {
            commands.push(Command::ToggleWorkspaceMenu);
        }
        if help.clicked() {
            commands.push(Command::OpenShortcuts);
        }
        if grid.clicked() {
            commands.push(Command::ToggleGridMenu);
        }

        // Invite-members card. The card is sized by its content (symbol + two
        // lines) instead of a fixed height, and the icon is centered against
        // the whole text block (spec-159).
        if ws.settings.sidebar_invite {
            // The bottom-up layout adds items upward, so this space creates the
            // gap between the account row and the invite card (spec-161).
            ui.add_space(SIDEBAR_INVITE_GAP);
            let card_inner = egui::Frame::NONE
                .fill(palette.callout)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(SPACE_12 as i8, SPACE_10 as i8))
                .show(ui, |ui| {
                    ui.set_width((width - 2.0 * SPACE_12).max(0.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_8;
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(ICON_SIZE), Sense::hover());
                        draw_person(ui.painter(), icon_rect, palette.muted);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = SPACE_2;
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(i18n::t("invite_members"))
                                        .size(FONT_ROW)
                                        .color(palette.accent),
                                )
                                .selectable(false),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(i18n::t("collaborate_team"))
                                        .size(FONT_CAPTION)
                                        .color(palette.muted),
                                )
                                .selectable(false),
                            );
                        });
                    });
                });
            let card = card_inner.response.rect;
            let card_resp = ui.interact(
                card,
                ui.scope_id().with("sidebar_invite_card"),
                Sense::click(),
            );
            if card_resp.hovered() {
                ui.painter().rect_stroke(
                    card,
                    CornerRadius::same(8),
                    Stroke::new(STROKE_HAIRLINE, palette.accent),
                    egui::StrokeKind::Inside,
                );
            }
            if card_resp.clicked() {
                commands.push(Command::OpenShare);
            }
            ui.add_space(SPACE_8);
        }

        // Customize sidebar toggles the in-place edit mode; the Done button
        // sits above the invite card, as in reference/customize-sidebar.png.
        if view.sidebar_customize {
            let (done, done_resp) =
                ui.allocate_exact_size(Vec2::new(width, SIDEBAR_DONE_HEIGHT), Sense::click());
            ui.painter()
                .rect_filled(done, CornerRadius::same(ROW_RADIUS), palette.accent);
            draw_glyph_centered(ui.painter(), done, "Done", FONT_ROW, Color32::WHITE);
            if done_resp.clicked() {
                commands.push(Command::SetSidebarCustomize(false));
            }
            ui.add_space(SPACE_8);
        } else if ws.settings.sidebar_customize {
            let (custom, custom_resp) =
                ui.allocate_exact_size(Vec2::new(width, SIDEBAR_CUSTOMIZE_HEIGHT), Sense::click());
            if custom_resp.hovered() {
                ui.painter()
                    .rect_filled(custom, CornerRadius::same(ROW_RADIUS), palette.hover);
            }
            draw_sliders(
                ui.painter(),
                Rect::from_min_size(
                    custom.min + Vec2::new(ROW_ICON_INSET, SPACE_6),
                    Vec2::splat(ICON_SIZE),
                ),
                palette.muted,
            );
            ui.painter().text(
                custom.min + Vec2::new(ROW_LABEL_INSET, SPACE_14),
                Align2::LEFT_CENTER,
                i18n::t("customize_sidebar"),
                FontId::proportional(FONT_CAPTION),
                palette.muted,
            );
            if custom_resp.clicked() {
                commands.push(Command::SetSidebarCustomize(true));
            }
            ui.add_space(SPACE_10);
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_sidebar_page_icon(
    painter: &egui::Painter,
    rect: Rect,
    page: &crate::model::Page,
    palette: &Palette,
) {
    if page.icon.trim().is_empty() {
        draw_page_state(painter, rect, palette.muted, page.has_content());
    } else {
        draw_page_icon(
            painter,
            rect,
            &page_icon_letter(&page.icon, &page.title),
            palette,
            false,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_tree(
    ui: &mut egui::Ui,
    ws: &Workspace,
    width: f32,
    view: &ViewState,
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

enum PageRowKind<'a> {
    Listed,
    Tree(&'a TreeRow),
    Shortcut(&'a crate::model::SidebarShortcut),
}

#[allow(clippy::too_many_arguments)]
fn render_sidebar_page_row(
    ui: &mut egui::Ui,
    ws: &Workspace,
    page: &crate::model::Page,
    kind: PageRowKind<'_>,
    width: f32,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::ui::widgets::{menu_popup, popover_frame};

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
    let shown = pointed || row.has_focus();
    if view.current_page == page.id && !view.library_open || pointed {
        let fill = if view.current_page == page.id && !view.library_open {
            palette.selected
        } else {
            palette.hover
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(ROW_RADIUS), fill);
    }
    let trailing = if shown { SPACE_46 } else { SPACE_8 };
    let indent = (ROW_ICON_INSET + tree.map_or(0, |row| row.depth) as f32 * ICON_SIZE)
        .min((width - trailing - SPACE_24).max(ROW_ICON_INSET));
    let glyph = Rect::from_center_size(
        Pos2::new(rect.left() + indent + ICON_SIZE / 2.0, rect.center().y),
        Vec2::splat(ICON_SIZE),
    );
    if let Some(branch) = tree.filter(|_| has_children) {
        draw_chevron(ui.painter(), glyph, branch.open, palette.muted);
    } else {
        draw_sidebar_page_icon(ui.painter(), glyph, page, palette);
    }
    let left = rect.left() + indent + SPACE_24;
    let label = egui::WidgetText::from(egui::RichText::new(title.as_ref()).size(FONT_ROW))
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (rect.right() - trailing - left).max(1.0),
            egui::FontSelection::Default,
        );
    ui.painter().galley(
        Pos2::new(left, rect.center().y - label.size().y / 2.0),
        label,
        palette.text,
    );
    row.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, row.enabled(), title.as_ref())
    });

    let button_rect = |offset: f32| {
        Rect::from_center_size(
            Pos2::new(rect.right() - offset, rect.center().y),
            Vec2::splat(SPACE_22),
        )
    };
    let more_rect = button_rect(SPACE_12);
    let plus_rect = button_rect(SPACE_34);
    // Register the ellipsis while its popup is open so its anchor survives
    // moving the cursor away from the row into the popup.
    let more = ui.interact(more_rect, row.id.with("actions"), Sense::click());
    let menu_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&more));
    if shown || more.has_focus() || menu_open {
        let more = more.on_hover_text(i18n::t("more"));
        draw_ellipsis(ui.painter(), more_rect.shrink(SPACE_4), palette.muted);
        menu_popup(&more, palette)
            .align(egui::RectAlign::RIGHT_START)
            .show(|ui| {
                sidebar_page_actions(ui, ws, page, palette, commands);
            });
    }
    if shown && !page.locked {
        let plus = ui
            .interact(plus_rect, row.id.with("add_child"), Sense::click())
            .on_hover_text(i18n::t("add_subpage"));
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
        if has_children
            && row
                .interact_pointer_pos()
                .is_some_and(|pos| glyph.contains(pos))
        {
            commands.push(Command::Sidebar(SidebarCmd::ToggleExpand(page.id.clone())));
        } else if ui.input(|input| input.modifiers.alt) {
            commands.push(Command::OpenShortcutPeek(
                page.id.clone(),
                super::super::commands::PeekMode::Side,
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
    ui.set_width(220.0);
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
