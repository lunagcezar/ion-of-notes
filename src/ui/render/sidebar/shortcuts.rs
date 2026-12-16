//! Interpret shortcut targets and dispatch their navigation actions.

use crate::i18n;
use crate::model::SidebarSectionSource;
use crate::model::Workspace;
use crate::ui::commands::Command;
use crate::ui::icons::draw_inbox;
use crate::ui::icons::draw_library;
use crate::ui::icons::draw_page;
use crate::ui::icons::draw_settings;
use crate::ui::view::ViewState;
use egui::Color32;
use egui::Rect;

pub(super) fn is_shortcut_group(section: &crate::model::SidebarSection) -> bool {
    section.source == SidebarSectionSource::Custom
        && section.id == format!("shortcuts-{}", section.tab)
}

pub(super) fn shortcut_title(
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

pub(super) fn open_shortcut(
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
            crate::ui::commands::PeekMode::Side,
        )),
        crate::model::ShortcutOpen::CenterPeek => commands.push(Command::OpenShortcutPeek(
            id,
            crate::ui::commands::PeekMode::Center,
        )),
    }
}

/// The `nav:` targets that can live inside a custom sidebar section. They are
/// not pages, so they carry their own glyph and action (spec-062).
#[derive(Clone, Copy)]
pub(super) enum NavShortcut {
    Library,
    Settings,
    Inbox,
    Home,
}

impl NavShortcut {
    pub(super) fn from_id(id: &str) -> Option<Self> {
        match id {
            "library" => Some(Self::Library),
            "settings" => Some(Self::Settings),
            "inbox" => Some(Self::Inbox),
            "home" => Some(Self::Home),
            _ => None,
        }
    }

    pub(super) fn label(self) -> String {
        match self {
            Self::Library => i18n::t("library"),
            Self::Settings => i18n::t("settings"),
            Self::Inbox => i18n::t("inbox"),
            Self::Home => "Home".to_string(),
        }
    }

    pub(super) fn draw(self) -> fn(&egui::Painter, Rect, Color32) {
        match self {
            Self::Library => draw_library,
            Self::Settings => draw_settings,
            Self::Inbox => draw_inbox,
            Self::Home => draw_page,
        }
    }

    pub(super) fn selected(self, view: &ViewState) -> bool {
        match self {
            Self::Library => view.library_open,
            Self::Settings => view.settings.open,
            Self::Inbox => view.inbox_open,
            Self::Home => false,
        }
    }

    pub(super) fn command(self, ws: &Workspace) -> Option<Command> {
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
