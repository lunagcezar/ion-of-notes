// ---- App / workspace / grid menus -----------------------------------------

//! App, workspace, grid and slash menus.

use crate::ui::commands::ServerCommand;
use egui::{Align2, CornerRadius, FontId, Pos2, Rect, Sense, Vec2};

use super::super::commands::{Command, SidebarCmd, SidebarMenu};
use super::super::palette::Palette;
use super::super::view::ViewState;
use super::super::widgets::{menu_button, menu_heading, popover_frame, popover_frame_compact};
use crate::model::{BlockKind, Workspace};
use crate::ui::constants::{
    APP_MENU_HINT_WIDTH, APP_MENU_LABEL_WIDTH, APP_MENU_WIDTH, COMPOSE_MENU_LEFT, COMPOSE_MENU_TOP,
    COMPOSE_MENU_WIDTH, FONT_CAPTION, FONT_MICRO, MENU_HINT_SIZE, MENU_TEXT_SIZE,
    POPOVER_GRID_WIDTH, POPOVER_SIDEBAR_WIDTH, POPOVER_WORKSPACE_WIDTH, SIDEBAR_ACCOUNT_HEIGHT,
    SIDEBAR_MENU_ROW_Y, SIDEBAR_MENU_SECTION_Y, SIDEBAR_MENU_SHORTCUT_Y, SIDEBAR_WIDTH,
    SLASH_MENU_MAX_HEIGHT, SPACE_2, SPACE_4, SPACE_6, SPACE_8, SPACE_10, SPACE_12, SPACE_14,
    SPACE_18, SPACE_28, SPACE_32, SPACE_46, TITLE_BAR_HEIGHT,
};

/// One app-menu section: title plus label/hint/command rows.
type AppMenuSection = (&'static str, Vec<(&'static str, &'static str, Command)>);

pub(crate) fn render_app_menu(ctx: &egui::Context, palette: &Palette, commands: &mut Vec<Command>) {
    let screen = ctx.viewport_rect();
    let sections: Vec<AppMenuSection> = vec![
        (
            "File",
            vec![
                ("New Tab", "Ctrl+T", Command::OpenNewTab),
                ("New Window", "Ctrl+Shift+N", Command::NoOp),
                (
                    "Reopen Last Closed Tab",
                    "Ctrl+Shift+T",
                    Command::ReopenClosedTab,
                ),
                ("Close Tab", "Ctrl+W", Command::CloseTab(usize::MAX)),
                ("---", "", Command::NoOp),
                ("Print…", "", Command::NoOp),
                ("Restart to Apply Update", "", Command::NoOp),
                ("---", "", Command::NoOp),
                ("Exit Without Saving Tabs", "Ctrl+Shift+Q", Command::NoOp),
                ("Exit", "", Command::WindowClose),
            ],
        ),
        (
            "Edit",
            vec![
                ("Undo", "Ctrl+Z", Command::Undo),
                ("Redo", "Ctrl+Shift+Z", Command::Redo),
                ("---", "", Command::NoOp),
                ("Copy link", "Ctrl+L", Command::CopyLink),
                ("Copy page name", "", Command::CopyPageName),
            ],
        ),
        (
            "View",
            vec![
                (
                    "Toggle sidebar",
                    "Ctrl+\\",
                    Command::Sidebar(SidebarCmd::Toggle),
                ),
                ("Zoom in", "Ctrl++", Command::ZoomIn),
                ("Zoom out", "Ctrl+-", Command::ZoomOut),
                ("Toggle theme", "Ctrl+Shift+L", Command::ToggleTheme),
                ("Full screen", "F11", Command::ToggleFullscreen),
            ],
        ),
        (
            "History",
            vec![
                ("Back", "Ctrl+[", Command::GoBack),
                ("Forward", "Ctrl+]", Command::GoForward),
                ("Version history", "", Command::OpenVersionHistory),
            ],
        ),
        (
            "Window",
            vec![
                ("Minimize", "", Command::WindowMinimize),
                ("Maximize", "", Command::WindowMaximize),
                ("Next tab", "Ctrl+Tab", Command::NextTab),
                ("Previous tab", "Ctrl+Shift+Tab", Command::PreviousTab),
            ],
        ),
        (
            "Help",
            vec![
                ("Keyboard shortcuts", "F1", Command::OpenShortcuts),
                ("Settings", "Ctrl+,", Command::OpenSettings),
            ],
        ),
    ];
    let active_id = egui::Id::unique("app_menu_active");
    let mut active = ctx
        .data(|data| data.get_temp::<usize>(active_id))
        .unwrap_or(0)
        .min(sections.len().saturating_sub(1));
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        commands.push(Command::CloseAppMenu);
        return;
    }
    let resp = egui::Window::new("app_menu")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_pos(Pos2::new(
            screen.left() + SPACE_6,
            screen.top() + TITLE_BAR_HEIGHT + SPACE_2,
        ))
        .default_width(APP_MENU_WIDTH)
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(APP_MENU_LABEL_WIDTH);
                    for (index, (title, _)) in sections.iter().enumerate() {
                        let response = menu_button(ui, title, "›", palette);
                        if response.hovered() || response.clicked() {
                            active = index;
                            ctx.data_mut(|data| data.insert_temp(active_id, index));
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_width(APP_MENU_HINT_WIDTH);
                    for (label, hint, cmd) in &sections[active].1 {
                        if *label == "---" {
                            ui.separator();
                            continue;
                        }
                        if menu_button(ui, label, hint, palette).clicked() {
                            commands.push(cmd.clone());
                            commands.push(Command::CloseAppMenu);
                        }
                    }
                });
            });
        });
    if let Some(inner) = resp
        && crate::ui::widgets::clicked_outside(ctx, inner.response.rect)
    {
        commands.push(Command::CloseAppMenu);
    }
}

/// The compose control in the app bar: new page/chat/meeting note/database.
pub(crate) fn render_compose_menu(
    ctx: &egui::Context,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let screen = ctx.viewport_rect();
    let items: &[(&str, &str, Command)] = &[
        ("New page", "Ctrl+N", Command::NewPage(None)),
        ("New chat", "soon", Command::NoOp),
        ("New meeting note", "soon", Command::NoOp),
        ("New database", "soon", Command::NoOp),
    ];
    let resp = egui::Window::new("compose_menu")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_pos(Pos2::new(
            screen.left() + COMPOSE_MENU_LEFT,
            screen.top() + COMPOSE_MENU_TOP,
        ))
        .default_width(COMPOSE_MENU_WIDTH)
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            for (label, hint, cmd) in items {
                if menu_button(ui, label, hint, palette).clicked() {
                    commands.push(cmd.clone());
                    commands.push(Command::CloseComposeMenu);
                }
            }
        });
    if let Some(inner) = resp
        && crate::ui::widgets::clicked_outside(ctx, inner.response.rect)
    {
        commands.push(Command::CloseComposeMenu);
    }
}
pub(crate) fn render_workspace_menu(
    ctx: &egui::Context,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let screen = ctx.viewport_rect();
    let anchor = ctx
        .data(|data| data.get_temp::<Rect>(egui::Id::unique("sidebar_account_rect")))
        .unwrap_or_else(|| {
            Rect::from_min_size(
                Pos2::new(screen.left() + SPACE_10, screen.bottom() - SPACE_46),
                Vec2::new(SIDEBAR_WIDTH - 2.0 * SPACE_10, SIDEBAR_ACCOUNT_HEIGHT),
            )
        });
    let resp = egui::Window::new("workspace_menu")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(Pos2::new(
            anchor.left(),
            anchor.top() - crate::ui::constants::POPOVER_GAP,
        ))
        .default_width(POPOVER_WORKSPACE_WIDTH)
        .frame(popover_frame_compact(palette))
        .show(ctx, |ui| {
            ui.set_width(POPOVER_WORKSPACE_WIDTH);
            let active_name = ws.name.as_str();
            let icon = crate::ui::icons::page_icon_letter(&ws.settings.icon, active_name);
            let detail = view
                .settings
                .account
                .profile
                .as_ref()
                .map_or(view.server.email.as_str(), |profile| profile.email.as_str());
            crate::ui::widgets::identity_row_with_avatar(
                ui,
                active_name,
                (!detail.is_empty()).then_some(detail),
                ui.available_width(),
                Sense::hover(),
                palette,
                |ui, avatar| {
                    crate::ui::icons::draw_page_icon(ui.painter(), avatar, &icon, palette, false);
                },
            );
            ui.add_space(SPACE_4);
            ui.separator();
            ui.add_space(SPACE_2);
            for (label, page, cmd) in [
                ("Workspace settings", Some("General"), Command::OpenSettings),
                ("Invite members", None, Command::OpenShare),
                ("Add account", Some("People"), Command::OpenSettings),
            ] {
                if menu_button(ui, &crate::i18n::ui_text(label), "", palette).clicked() {
                    if let Some(page) = page {
                        commands.push(Command::SetSettingsPage(page.to_string()));
                    }
                    commands.push(cmd);
                    commands.push(Command::CloseWorkspaceMenu);
                }
            }
            ui.add_space(SPACE_4);
            ui.separator();
            ui.add_space(SPACE_2);
            menu_heading(ui, &crate::i18n::ui_text("Workspaces"), palette);
            if let Some(error) = &view.page_status {
                ui.colored_label(palette.danger, error);
            }
            for workspace in &view.workspaces {
                let hint = if workspace.active { "✓" } else { "" };
                if menu_button(ui, &workspace.name, hint, palette).clicked() {
                    commands.push(Command::SwitchWorkspace(workspace.id.clone()));
                }
            }
            if menu_button(
                ui,
                &crate::i18n::ui_text("Create new workspace"),
                "",
                palette,
            )
            .clicked()
            {
                commands.push(Command::OpenWorkspaceCreate);
            }
            if menu_button(ui, &crate::i18n::ui_text("Rename workspace"), "", palette).clicked() {
                commands.push(Command::OpenWorkspaceRename);
            }
            if view.workspaces.len() > 1
                && !view.server.connected
                && menu_button(
                    ui,
                    &crate::i18n::ui_text("Manage local workspaces"),
                    "",
                    palette,
                )
                .clicked()
            {
                commands.push(Command::OpenSettings);
                commands.push(Command::SetSettingsPage("General".to_string()));
            }
            ui.add_space(SPACE_4);
            ui.separator();
            ui.add_space(SPACE_2);
            if menu_button(ui, &crate::i18n::ui_text("Log out"), "", palette).clicked() {
                commands.push(Command::Server(ServerCommand::DisconnectServer));
                commands.push(Command::CloseWorkspaceMenu);
            }
        });
    if let Some(inner) = resp
        && crate::ui::widgets::clicked_outside(ctx, inner.response.rect)
    {
        commands.push(Command::CloseWorkspaceMenu);
    }
}
/// The Add shortcut / Add section / row-settings popover used by customize
/// sidebar mode (spec-062).
pub(crate) fn render_sidebar_menu(
    ctx: &egui::Context,
    menu: &SidebarMenu,
    ws: &Workspace,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let screen = ctx.viewport_rect();
    let anchor = ctx.data(|data| data.get_temp::<Rect>(egui::Id::unique("sidebar_row_anchor")));
    let submenu_open = egui::Popup::is_any_open(ctx);
    let fallback_y = match menu {
        SidebarMenu::Shortcut => SIDEBAR_MENU_SHORTCUT_Y,
        SidebarMenu::Section => SIDEBAR_MENU_SECTION_Y,
        _ => SIDEBAR_MENU_ROW_Y,
    };
    let pos = anchor.map_or(
        Pos2::new(screen.left() + SPACE_12, screen.top() + fallback_y),
        |rect| {
            if matches!(
                menu,
                SidebarMenu::Tab(_) | SidebarMenu::RenameTab(_) | SidebarMenu::AddTab
            ) {
                Pos2::new(rect.left(), rect.bottom() + SPACE_4)
            } else {
                let popup_width = POPOVER_SIDEBAR_WIDTH + SPACE_18;
                let right = rect.right() + SPACE_4;
                let x = if right + popup_width <= screen.right() {
                    right
                } else {
                    (rect.left() - popup_width - SPACE_4).max(screen.left())
                };
                Pos2::new(x, rect.top())
            }
        },
    );
    let preset = view
        .sidebar_preset
        .as_ref()
        .filter(|_| view.settings.open && view.settings.page == "Sidebar");
    let layout = preset.map_or(&view.sidebar_layout, |preset| &preset.layout);
    let query_id = egui::Id::unique(("sidebar_menu_query", menu));
    let resp = egui::Window::new("sidebar_menu")
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fade_out(false)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_pos(pos)
        .default_width(POPOVER_SIDEBAR_WIDTH)
        .frame(popover_frame_compact(palette))
        .show(ctx, |ui| {
            crate::ui::autoscroll::ScrollArea::vertical()
                .max_height((screen.bottom() - pos.y - SPACE_14).max(150.0))
                .show(ui, |ui| {
                    ui.set_width(POPOVER_SIDEBAR_WIDTH);
                    let title = match menu {
                        SidebarMenu::Shortcut => "Add shortcut",
                        SidebarMenu::Section => "Add section",
                        SidebarMenu::RowSettings { .. } => "Row settings",
                        SidebarMenu::Tab(_) => "Sidebar tab",
                        SidebarMenu::RenameTab(_) => "Rename tab",
                        SidebarMenu::AddTab => "Add tab",
                    };
                    ui.label(
                        egui::RichText::new(title)
                            .size(FONT_CAPTION)
                            .strong()
                            .color(palette.text),
                    );
                    ui.add_space(SPACE_4);
                    match menu {
                        SidebarMenu::Shortcut => {
                            let mut query: String =
                                ctx.data(|data| data.get_temp(query_id).unwrap_or_default());
                            if crate::ui::widgets::input_field(
                                ui,
                                &mut query,
                                &crate::i18n::ui_text("Search shortcuts..."),
                                ui.available_width(),
                                false,
                                256,
                                palette,
                            )
                            .changed()
                            {
                                ctx.data_mut(|data| data.insert_temp(query_id, query.clone()));
                            }
                            let query = query.trim().to_lowercase();
                            let matches = |label: &str| {
                                query.is_empty() || label.to_lowercase().contains(&query)
                            };
                            if matches("New page")
                                && menu_button(ui, "New page", "Ctrl+N", palette).clicked()
                            {
                                commands.push(Command::NewPage(None));
                                commands.push(Command::CloseSidebarMenu);
                            }
                            for label in
                                ["New chat", "New meeting note", "New database", "New agent"]
                            {
                                if matches(label) {
                                    menu_button(ui, label, "soon", palette);
                                }
                            }
                            ui.separator();
                            for (label, id) in [
                                ("Settings", "nav:settings"),
                                ("Library", "nav:library"),
                                ("Inbox", "nav:inbox"),
                            ] {
                                if matches(label) && menu_button(ui, label, "", palette).clicked() {
                                    commands.push(Command::AddSidebarShortcut(
                                        id.to_string(),
                                        label.to_string(),
                                    ));
                                    commands.push(Command::CloseSidebarMenu);
                                }
                            }
                            ui.separator();
                            ui.label(
                                egui::RichText::new("Pages")
                                    .size(FONT_MICRO)
                                    .color(palette.muted),
                            );
                            for page in ws.pages.iter().filter(|page| {
                                !page.trashed && !page.archived && matches(&page.title)
                            }) {
                                if menu_button(ui, &page.title, "", palette).clicked() {
                                    commands.push(Command::AddSidebarShortcut(
                                        page.id.clone(),
                                        page.title.clone(),
                                    ));
                                    commands.push(Command::CloseSidebarMenu);
                                }
                            }
                        }
                        SidebarMenu::Section => {
                            let mut query: String =
                                ctx.data(|data| data.get_temp(query_id).unwrap_or_default());
                            if crate::ui::widgets::input_field(
                                ui,
                                &mut query,
                                &crate::i18n::ui_text("Search sections..."),
                                ui.available_width(),
                                false,
                                256,
                                palette,
                            )
                            .changed()
                            {
                                ctx.data_mut(|data| data.insert_temp(query_id, query.clone()));
                            }
                            let query = query.trim().to_lowercase();
                            let matches = |label: &str| {
                                query.is_empty() || label.to_lowercase().contains(&query)
                            };
                            let items: &[(&str, crate::model::SidebarSectionSource)] = &[
                                ("Favorites", crate::model::SidebarSectionSource::Favorites),
                                ("Private", crate::model::SidebarSectionSource::Private),
                                ("Blank section", crate::model::SidebarSectionSource::Custom),
                                ("Recents", crate::model::SidebarSectionSource::Custom),
                                ("Shared", crate::model::SidebarSectionSource::Shared),
                                ("Pinned", crate::model::SidebarSectionSource::Custom),
                                ("Chats", crate::model::SidebarSectionSource::Custom),
                                ("Agents", crate::model::SidebarSectionSource::Custom),
                                (
                                    "Upcoming events",
                                    crate::model::SidebarSectionSource::Custom,
                                ),
                                (
                                    "AI Meeting Notes",
                                    crate::model::SidebarSectionSource::Custom,
                                ),
                                ("Developer", crate::model::SidebarSectionSource::Custom),
                            ];
                            for (label, source) in items {
                                if matches(label) && menu_button(ui, label, "", palette).clicked() {
                                    commands.push(Command::AddSidebarSection(
                                        (*label).to_string(),
                                        *source,
                                    ));
                                    commands.push(Command::CloseSidebarMenu);
                                }
                            }
                        }
                        SidebarMenu::RowSettings { section, shortcut } => {
                            sidebar_row_menu(
                                ui,
                                layout,
                                preset.is_some(),
                                section,
                                shortcut.as_deref(),
                                palette,
                                commands,
                            );
                        }
                        SidebarMenu::Tab(id) => {
                            if let Some(tab) = layout.tabs.iter().find(|tab| &tab.id == id) {
                                sidebar_tab_menu(
                                    ui,
                                    tab,
                                    layout.tabs.len() > 1,
                                    &ws.settings.sidebar_presets,
                                    palette,
                                    commands,
                                );
                            }
                        }
                        SidebarMenu::RenameTab(id) => {
                            if let Some(tab) = layout.tabs.iter().find(|tab| &tab.id == id) {
                                sidebar_rename_tab(ui, tab, palette, commands);
                            }
                        }
                        SidebarMenu::AddTab => {
                            if menu_button(
                                ui,
                                &crate::i18n::ui_text("New personal tab"),
                                "",
                                palette,
                            )
                            .clicked()
                            {
                                commands.extend([
                                    Command::Sidebar(SidebarCmd::AddTab),
                                    Command::CloseSidebarMenu,
                                ]);
                            }
                            if !layout.tabs.iter().any(|tab| tab.id == "workspace")
                                && menu_button(
                                    ui,
                                    &crate::i18n::ui_text("Restore Home tab"),
                                    "",
                                    palette,
                                )
                                .clicked()
                            {
                                commands.extend([
                                    Command::Sidebar(SidebarCmd::RestoreHomeTab),
                                    Command::CloseSidebarMenu,
                                ]);
                            }
                            let mut available = ws
                                .settings
                                .sidebar_presets
                                .iter()
                                .filter(|preset| {
                                    !layout
                                        .tabs
                                        .iter()
                                        .any(|tab| tab.preset_id.as_deref() == Some(&preset.id))
                                })
                                .peekable();
                            if available.peek().is_some() {
                                ui.separator();
                                menu_heading(
                                    ui,
                                    &crate::i18n::ui_text("Workspace presets"),
                                    palette,
                                );
                            }
                            for preset in available {
                                if let Some(tab) = preset.tab()
                                    && menu_button(
                                        ui,
                                        &tab.title,
                                        if preset.is_default {
                                            "Default"
                                        } else {
                                            "Optional"
                                        },
                                        palette,
                                    )
                                    .clicked()
                                {
                                    commands.extend([
                                        Command::Sidebar(SidebarCmd::AddPreset(preset.id.clone())),
                                        Command::CloseSidebarMenu,
                                    ]);
                                }
                            }
                        }
                    }
                });
        });
    if let Some(inner) = resp
        && !commands
            .iter()
            .any(|command| matches!(command, Command::OpenSidebarMenu(_)))
        && !submenu_open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input(|i| i.pointer.any_click())
        && ctx.input(|i| {
            i.pointer.interact_pos().is_some_and(|p| {
                !inner.response.rect.contains(p) && anchor.is_none_or(|anchor| !anchor.contains(p))
            })
        })
    {
        commands.push(Command::CloseSidebarMenu);
    }
}

fn sidebar_tab_menu(
    ui: &mut egui::Ui,
    tab: &crate::model::SidebarTab,
    can_delete: bool,
    presets: &[crate::model::SidebarPreset],
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    if menu_button(ui, &crate::i18n::ui_text("Rename"), "", palette).clicked() {
        ui.data_mut(|data| data.remove::<crate::model::SidebarTab>(rename_draft_id(&tab.id)));
        commands.push(Command::OpenSidebarMenu(SidebarMenu::RenameTab(
            tab.id.clone(),
        )));
    }
    if can_delete && menu_button(ui, &crate::i18n::ui_text("Delete tab"), "", palette).clicked() {
        commands.extend([
            Command::Sidebar(SidebarCmd::RemoveTab(tab.id.clone())),
            Command::CloseSidebarMenu,
        ]);
    }
    let source = tab
        .preset_id
        .as_deref()
        .filter(|id| presets.iter().any(|preset| preset.id == *id));
    ui.separator();
    if source.is_some()
        && menu_button(ui, &crate::i18n::ui_text("Reset tab"), "", palette).clicked()
    {
        commands.extend([
            Command::Sidebar(SidebarCmd::ResetPresetTab(tab.id.clone())),
            Command::CloseSidebarMenu,
        ]);
    }
    if menu_button(ui, &crate::i18n::ui_text("Manage preset"), "", palette).clicked() {
        commands.extend([
            Command::OpenSettings,
            Command::SetSettingsQuery(String::new()),
            Command::SetSettingsPage("Sidebar".to_owned()),
        ]);
        if let Some(id) = source {
            commands.push(Command::Sidebar(SidebarCmd::EditPreset(Some(
                id.to_owned(),
            ))));
        }
    }
}

fn rename_draft_id(id: &str) -> egui::Id {
    egui::Id::unique(("sidebar_rename_draft", id))
}

fn sidebar_rename_tab(
    ui: &mut egui::Ui,
    tab: &crate::model::SidebarTab,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::i18n::ui_text;
    use crate::ui::widgets::{ButtonStyle, action_button, input_field};

    let key = rename_draft_id(&tab.id);
    let saved = ui.data(|data| data.get_temp::<crate::model::SidebarTab>(key));
    let first_frame = saved.is_none();
    let mut draft = saved.unwrap_or_else(|| tab.clone());
    let response = ui
        .horizontal(|ui| {
            if let Some(icon) = crate::ui::render::sidebar_icon_picker(ui, &draft, palette) {
                draft.icon = icon;
            }
            input_field(
                ui,
                &mut draft.title,
                &ui_text("Tab name"),
                ui.available_width(),
                false,
                80,
                palette,
            )
        })
        .inner;
    if first_frame {
        response.request_focus();
    }
    ui.data_mut(|data| data.insert_temp(key, draft.clone()));
    let save = ui
        .add_enabled_ui(!draft.title.trim().is_empty(), |ui| {
            action_button(
                ui,
                &ui_text("Save changes"),
                ButtonStyle::Primary,
                None,
                palette,
            )
        })
        .inner;
    if !draft.title.trim().is_empty()
        && (save.clicked()
            || response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)))
    {
        commands.extend([
            Command::Sidebar(SidebarCmd::RenameTab(draft.id, draft.title, draft.icon)),
            Command::CloseSidebarMenu,
        ]);
    }
}

fn sidebar_row_menu(
    ui: &mut egui::Ui,
    layout: &crate::model::SidebarLayout,
    editing_preset: bool,
    section_id: &str,
    shortcut_id: Option<&str>,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::model::ShortcutOpen;
    use crate::ui::widgets::{input_field, menu_branch, menu_heading};

    let Some((index, section)) = layout
        .sections
        .iter()
        .enumerate()
        .find(|(_, section)| section.id == section_id)
    else {
        return;
    };
    let shortcut =
        shortcut_id.and_then(|id| section.shortcuts.iter().find(|shortcut| shortcut.id == id));
    let right = egui::RectAlign::RIGHT_START;
    let make = || section_id.to_owned();
    let mut perform = |command| {
        commands.push(command);
        commands.push(Command::CloseSidebarMenu);
    };
    match shortcut {
        Some(shortcut) if shortcut.page_id == "nav:settings" => {
            menu_branch(
                ui,
                &crate::i18n::ui_text("Settings panel"),
                right,
                palette,
                |ui| {
                    let id = ui.scope_id().with("panel_query");
                    let mut query = ui.data(|data| data.get_temp::<String>(id).unwrap_or_default());
                    if input_field(
                        ui,
                        &mut query,
                        &crate::i18n::ui_text("Search panels…"),
                        ui.available_width(),
                        false,
                        100,
                        palette,
                    )
                    .changed()
                    {
                        ui.data_mut(|data| data.insert_temp(id, query.clone()));
                    }
                    let needle = query.trim().to_lowercase();
                    if menu_button(
                        ui,
                        &crate::i18n::ui_text("Default panel"),
                        if shortcut.settings_panel.is_none() {
                            "✓"
                        } else {
                            ""
                        },
                        palette,
                    )
                    .clicked()
                    {
                        perform(Command::Sidebar(SidebarCmd::ShortcutPanel(
                            make(),
                            shortcut.id.clone(),
                            None,
                        )));
                    }
                    for (group, entries) in super::settings::SETTINGS_NAV {
                        let panels = entries
                            .iter()
                            .filter(|(label, _)| label.to_lowercase().contains(&needle))
                            .filter(|(label, _)| {
                                !matches!(
                                    *label,
                                    "Requests"
                                        | "Meeting notes"
                                        | "Connections"
                                        | "Automation"
                                        | "Analytics"
                                )
                            });
                        let mut panels = panels.peekable();
                        if panels.peek().is_some() {
                            menu_heading(ui, group, palette);
                        }
                        for (label, _) in panels {
                            let current = shortcut.settings_panel.as_deref() == Some(*label);
                            if menu_button(ui, label, if current { "✓" } else { "" }, palette)
                                .clicked()
                            {
                                perform(Command::Sidebar(SidebarCmd::ShortcutPanel(
                                    make(),
                                    shortcut.id.clone(),
                                    Some((*label).to_owned()),
                                )));
                            }
                        }
                    }
                },
            );
        }
        Some(shortcut) if !shortcut.page_id.starts_with("nav:") => {
            menu_branch(ui, &crate::i18n::ui_text("Open in"), right, palette, |ui| {
                for (label, mode) in [
                    ("Full page", ShortcutOpen::FullPage),
                    ("Side peek", ShortcutOpen::SidePeek),
                    ("Center peek", ShortcutOpen::CenterPeek),
                ] {
                    if menu_button(
                        ui,
                        label,
                        if mode == shortcut.open_in { "✓" } else { "" },
                        palette,
                    )
                    .clicked()
                    {
                        perform(Command::Sidebar(SidebarCmd::ShortcutOpen(
                            make(),
                            shortcut.id.clone(),
                            mode,
                        )));
                    }
                }
            });
        }
        None => {
            menu_branch(
                ui,
                &crate::i18n::ui_text("Show entries"),
                right,
                palette,
                |ui| {
                    for limit in [
                        Some(5),
                        Some(10),
                        Some(15),
                        Some(20),
                        Some(50),
                        Some(100),
                        None,
                    ] {
                        let label = limit
                            .map_or_else(|| "All entries".to_owned(), |n| format!("{n} entries"));
                        if menu_button(
                            ui,
                            &label,
                            if section.entry_limit == limit {
                                "✓"
                            } else {
                                ""
                            },
                            palette,
                        )
                        .clicked()
                        {
                            perform(Command::Sidebar(SidebarCmd::SectionLimit(make(), limit)));
                        }
                    }
                },
            );
        }
        _ => {}
    }
    let moves = if let Some(shortcut) = shortcut {
        let siblings: Vec<_> = layout
            .sections
            .iter()
            .filter(|item| item.tab == section.tab)
            .flat_map(|group| {
                group
                    .shortcuts
                    .iter()
                    .enumerate()
                    .map(move |(index, row)| (group, index, row))
            })
            .collect();
        let current = siblings
            .iter()
            .position(|(group, _, row)| group.id == section_id && row.id == shortcut.id);
        [false, true].map(|down| {
            let current = current?;
            let target = if down {
                current + 1
            } else {
                current.checked_sub(1)?
            };
            let (group, at, _) = siblings.get(target)?;
            let insert = if down && group.id != section_id {
                at + 1
            } else {
                *at
            };
            Some(SidebarCmd::MoveShortcut(
                make(),
                shortcut.id.clone(),
                group.id.clone(),
                Some(insert),
            ))
        })
    } else {
        let peer = |i: usize| {
            layout.sections[i].tab == section.tab
                && !layout.sections[i].id.starts_with("shortcuts-")
        };
        [
            (0..index).rev().find(|i| peer(*i)),
            (index + 1..layout.sections.len()).find(|i| peer(*i)),
        ]
        .map(|neighbor| neighbor.map(|index| SidebarCmd::MoveSection(make(), index)))
    };
    for (label, command) in ["Move up", "Move down"].into_iter().zip(moves) {
        if let Some(command) = command
            && menu_button(ui, label, "", palette).clicked()
        {
            perform(Command::Sidebar(command));
        }
    }
    if !editing_preset {
        menu_branch(
            ui,
            &crate::i18n::ui_text("Move to tab"),
            right,
            palette,
            |ui| {
                for tab in &layout.tabs {
                    let active = tab.id == section.tab;
                    if menu_button(ui, &tab.title, if active { "✓" } else { "" }, palette).clicked()
                        && !active
                    {
                        perform(Command::Sidebar(SidebarCmd::MoveToTab(
                            make(),
                            shortcut_id.map(str::to_owned),
                            Some(tab.id.clone()),
                        )));
                    }
                }
                if menu_button(ui, &crate::i18n::ui_text("New tab"), "", palette).clicked() {
                    perform(Command::Sidebar(SidebarCmd::MoveToTab(
                        make(),
                        shortcut_id.map(str::to_owned),
                        None,
                    )));
                }
            },
        );
    }
    ui.separator();
    let rename_id = ui.scope_id().with(("rename", section_id, shortcut_id));
    let mut rename = ui
        .data(|data| data.get_temp::<String>(rename_id))
        .unwrap_or_else(|| {
            shortcut.map_or_else(|| section.title.clone(), |shortcut| shortcut.label.clone())
        });
    if input_field(
        ui,
        &mut rename,
        &crate::i18n::ui_text("Name"),
        ui.available_width(),
        false,
        80,
        palette,
    )
    .changed()
    {
        ui.data_mut(|data| data.insert_temp(rename_id, rename.clone()));
    }
    if !rename.trim().is_empty()
        && menu_button(ui, &crate::i18n::ui_text("Apply name"), "", palette).clicked()
    {
        perform(match shortcut_id {
            Some(shortcut) => Command::RenameSidebarShortcut(make(), shortcut.to_owned(), rename),
            None => Command::RenameSidebarSection(make(), rename),
        });
    }
    if menu_button(
        ui,
        if shortcut.is_some() {
            "Remove shortcut"
        } else {
            "Remove section"
        },
        "",
        palette,
    )
    .clicked()
    {
        perform(match shortcut_id {
            Some(shortcut) => Command::RemoveSidebarShortcut(make(), shortcut.to_owned()),
            None => Command::RemoveSidebarSection(make()),
        });
    }
}

pub(crate) fn render_grid_menu(
    ctx: &egui::Context,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    let items = vec![
        ("Library", "", Command::OpenLibrary),
        (
            "Skills",
            "",
            Command::SetSettingsPage("AI assistant".into()),
        ),
        ("Trash", "", Command::OpenLibrary),
        ("---", "", Command::NoOp),
        ("Settings", "", Command::OpenSettings),
    ];
    let screen = ctx.viewport_rect();
    let anchor = ctx
        .data(|data| data.get_temp::<Rect>(egui::Id::unique("sidebar_grid_rect")))
        .unwrap_or_else(|| {
            Rect::from_min_size(
                Pos2::new(
                    screen.left() + SIDEBAR_WIDTH - SPACE_32,
                    screen.bottom() - SPACE_46,
                ),
                Vec2::new(SPACE_18, SIDEBAR_ACCOUNT_HEIGHT),
            )
        });
    let resp = egui::Window::new("grid_menu")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(Pos2::new(
            anchor.left(),
            anchor.top() - crate::ui::constants::POPOVER_GAP,
        ))
        .default_width(POPOVER_GRID_WIDTH)
        .frame(popover_frame_compact(palette))
        .show(ctx, |ui| {
            for (label, hint, cmd) in &items {
                if *label == "---" {
                    ui.separator();
                    continue;
                }
                if menu_button(ui, label, hint, palette).clicked() {
                    commands.push(cmd.clone());
                    commands.push(Command::CloseGridMenu);
                }
            }
        });
    if let Some(inner) = resp
        && crate::ui::widgets::clicked_outside(ctx, inner.response.rect)
    {
        commands.push(Command::CloseGridMenu);
    }
}

/// One entry of the block menu: a label and the kind it turns the block into.
/// Entries without a kind are display-only placeholders for features that are
/// deliberately out of scope (media, embeds, databases).
fn slash_item(ui: &mut egui::Ui, label: &str, hint: &str, palette: &Palette) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), SPACE_28), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), palette.hover);
    }
    crate::ui::widgets::paint_focus_outline(ui, &response, CornerRadius::same(5), palette);
    ui.painter().text(
        rect.min + Vec2::new(SPACE_8, SPACE_14),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(MENU_TEXT_SIZE),
        palette.text,
    );
    if !hint.is_empty() {
        ui.painter().text(
            rect.max + Vec2::new(-SPACE_8, -SPACE_14),
            Align2::RIGHT_CENTER,
            hint,
            FontId::proportional(MENU_HINT_SIZE),
            palette.muted,
        );
    }
    response
}

fn slash_group(ui: &mut egui::Ui, title: &str, palette: &Palette) {
    ui.add_space(SPACE_6);
    ui.label(
        egui::RichText::new(title)
            .size(FONT_MICRO)
            .color(palette.muted),
    );
    ui.add_space(SPACE_2);
}

/// The block menu opened by the "+", the six-dot handle or typing "/".
/// It mirrors the categorized menu in the attachments (Suggested, Basic
/// blocks, Media, Database, Advanced blocks, Inline, Embeds).
/// One block-menu entry: label, shortcut hint and the kind it applies.
type SlashEntry = (&'static str, &'static str, Option<BlockKind>);
/// A titled group of block-menu entries.
type SlashGroup = (&'static str, &'static [SlashEntry]);

#[allow(clippy::too_many_lines)]
pub(crate) fn render_slash(
    ctx: &egui::Context,
    block: &str,
    view: &ViewState,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        commands.push(Command::CloseSlash);
        return;
    }
    let query = view.slash_query.trim().to_lowercase();
    let matches = |label: &str| query.is_empty() || label.to_lowercase().contains(&query);
    let groups: &[SlashGroup] = &[
        (
            "Suggested",
            &[
                ("AI Meeting Notes", "", None),
                ("HTML · Embeds", "", None),
                ("AI Image", "", None),
            ],
        ),
        (
            "Basic blocks",
            &[
                ("Text", "", Some(BlockKind::Paragraph)),
                ("Heading 1", "#", Some(BlockKind::Heading1)),
                ("Heading 2", "##", Some(BlockKind::Heading2)),
                ("Heading 3", "###", Some(BlockKind::Heading3)),
                ("Bulleted list", "-", Some(BlockKind::Bulleted)),
                ("Numbered list", "1.", Some(BlockKind::Numbered)),
                ("To-do list", "[]", Some(BlockKind::Todo)),
                ("Quote", "\"", Some(BlockKind::Quote)),
                ("Callout", "", Some(BlockKind::Callout)),
                ("Code", "", Some(BlockKind::Code)),
                ("Divider", "---", Some(BlockKind::Divider)),
            ],
        ),
        (
            "Media",
            &[
                ("Image", "", None),
                ("Video", "", None),
                ("Audio", "", None),
                ("File", "", None),
                ("Web bookmark", "", None),
            ],
        ),
        (
            "Database",
            &[
                ("Table view", "", None),
                ("Board view", "", None),
                ("Gallery view", "", None),
                ("List view", "", None),
            ],
        ),
        (
            "Advanced blocks",
            &[
                ("Table of contents", "", None),
                ("Block equation", "", None),
                ("Button", "", None),
                ("Breadcrumb", "", None),
                ("Tabs", "", None),
                ("Synced block", "", None),
            ],
        ),
        (
            "Inline",
            &[
                ("Mention a person", "", None),
                ("Mention a page", "", None),
                ("Date or reminder", "", None),
                ("Emoji", "", None),
            ],
        ),
        (
            "Embeds",
            &[
                ("Embed", "", None),
                ("Google Drive", "", None),
                ("Tweet", "", None),
            ],
        ),
    ];

    let popup = egui::Window::new("slash_menu")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_pos(view.slash_pos)
        .default_width(POPOVER_SIDEBAR_WIDTH)
        .frame(popover_frame(palette))
        .show(ctx, |ui| {
            if view.slash_actions {
                render_block_actions(ui, block, palette, commands);
                return;
            }
            crate::ui::autoscroll::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height(SLASH_MENU_MAX_HEIGHT)
                .show(ui, |ui| {
                    let mut shown = 0;
                    for (title, items) in groups {
                        let visible: Vec<_> = items
                            .iter()
                            .filter(|(label, _, _)| matches(label))
                            .collect();
                        if visible.is_empty() {
                            continue;
                        }
                        slash_group(ui, title, palette);
                        for (label, hint, kind) in visible {
                            shown += 1;
                            if slash_item(ui, label, hint, palette).clicked()
                                && let Some(kind) = kind
                            {
                                commands.push(Command::SetBlockKind(block.to_string(), *kind));
                            }
                        }
                    }
                    if shown == 0 {
                        ui.add_space(SPACE_6);
                        ui.label(
                            egui::RichText::new(format!("No blocks match “{query}”"))
                                .size(FONT_CAPTION)
                                .color(palette.muted),
                        );
                    }
                });
            ui.add_space(SPACE_6);
            ui.separator();
            ui.add_space(SPACE_4);
            if slash_item(ui, "Delete block", "", palette).clicked() {
                commands.push(Command::DeleteBlock(block.to_string()));
                commands.push(Command::CloseSlash);
            }
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Type to filter…")
                        .size(FONT_CAPTION)
                        .color(palette.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Close menu  esc")
                                    .size(FONT_MICRO)
                                    .color(palette.muted),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        commands.push(Command::CloseSlash);
                    }
                });
            });
        });
    if let Some(popup) = popup
        && ctx.input(|input| {
            input.pointer.any_click()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !popup.response.rect.contains(pos))
        })
    {
        commands.push(Command::CloseSlash);
    }
}

fn render_block_actions(
    ui: &mut egui::Ui,
    block: &str,
    palette: &Palette,
    commands: &mut Vec<Command>,
) {
    use crate::i18n::t;

    slash_group(ui, &t("block_actions"), palette);
    for (key, action) in [
        ("duplicate", Command::DuplicateBlock(block.into())),
        ("comment", Command::OpenBlockComments(block.into())),
        ("delete", Command::DeleteBlock(block.into())),
    ] {
        if slash_item(ui, &t(key), "", palette).clicked() {
            commands.push(action);
            commands.push(Command::CloseSlash);
        }
    }
    egui::CollapsingHeader::new(t("change_block_type")).show(ui, |ui| {
        for &kind in crate::ui::block_selection::turn_into_kinds() {
            if slash_item(ui, kind.label(), "", palette).clicked() {
                commands.push(Command::SetBlockKind(block.into(), kind));
            }
        }
    });
}
