//! Preferences owned by this desktop installation.

use serde::{Deserialize, Serialize};

use super::format::{DateStyle, DisplayTimeZone};
use crate::model::{NumberFormat, TimeFormat, Workspace};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum ThemeChoice {
    System,
    Light,
    #[default]
    Dark,
}

impl ThemeChoice {
    pub(super) fn is_dark(self, ctx: &egui::Context) -> bool {
        match self {
            Self::System => ctx.system_theme().unwrap_or(egui::Theme::Dark) == egui::Theme::Dark,
            Self::Dark => true,
            Self::Light => false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Startup {
    #[serde(alias = "LastVisited")]
    #[default]
    RestoreTabs,
    #[serde(alias = "WorkspaceHome")]
    DefaultPage,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefaultDestination {
    #[default]
    LastVisited,
    #[serde(alias = "WorkspaceHome")]
    TopPage,
    Library,
    Assistant,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTabs {
    pub pages: Vec<String>,
    pub active: usize,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DesktopLanding {
    pub pages: Vec<String>,
    pub active: usize,
    pub surface: Option<DefaultDestination>,
}

pub fn desktop_landing(
    workspace: &Workspace,
    destination: DefaultDestination,
    saved: Option<&SavedTabs>,
    last_visited: Option<&str>,
) -> DesktopLanding {
    let visible = |id: &str| {
        workspace
            .page(id)
            .filter(|page| !page.archived && !page.trashed)
    };
    if let Some(saved) = saved {
        let mut landing = DesktopLanding::default();
        for (index, id) in saved.pages.iter().enumerate() {
            if visible(id).is_some() {
                if index <= saved.active {
                    landing.active = landing.pages.len();
                }
                landing.pages.push(id.clone());
            }
        }
        if !landing.pages.is_empty() {
            return landing;
        }
    }
    let previous = (destination == DefaultDestination::LastVisited)
        .then_some(last_visited)
        .flatten()
        .and_then(visible);
    let page = previous.or_else(|| {
        workspace
            .children(None)
            .into_iter()
            .find(|page| !page.archived && !page.trashed)
    });
    DesktopLanding {
        pages: page.into_iter().map(|page| page.id.clone()).collect(),
        active: 0,
        surface: match destination {
            DefaultDestination::Library | DefaultDestination::Assistant => Some(destination),
            _ => None,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct DevicePreferences {
    pub theme: ThemeChoice,
    pub high_contrast: bool,
    pub enter_new_line: bool,
    pub language: String,
    pub dictionaries: crate::spelling::DictionaryPreferences,
    pub number_format: Option<NumberFormat>,
    pub time_format: Option<TimeFormat>,
    pub date_style: DateStyle,
    pub time_zone: DisplayTimeZone,
    pub manual_time_zone: Option<String>,
    pub monday_first: bool,
    pub new_tab_search: bool,
    pub auto_hide_tabs: bool,
    pub quick_search: bool,
    pub command_shortcut: String,
    pub assistant_shortcut: String,
    pub open_at_login: bool,
    pub background_at_login: bool,
    pub comment_attention: bool,
    pub comment_banners: bool,
    pub start_page: Startup,
    pub tab_page: DefaultDestination,
    pub remember_last_page: bool,
    pub last_page: Option<(String, String)>,
    pub saved_tabs: std::collections::BTreeMap<String, SavedTabs>,
    pub ai_approvals: std::collections::BTreeMap<String, super::AiApprovalMode>,
    pub sidebar_layouts: std::collections::BTreeMap<String, crate::model::SidebarLayout>,
}

impl Default for DevicePreferences {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::default(),
            high_contrast: false,
            enter_new_line: true,
            language: "en".into(),
            dictionaries: Default::default(),
            number_format: None,
            time_format: None,
            date_style: DateStyle::default(),
            time_zone: DisplayTimeZone::default(),
            manual_time_zone: None,
            monday_first: false,
            new_tab_search: true,
            auto_hide_tabs: false,
            quick_search: false,
            command_shortcut: "Ctrl+Shift+K".into(),
            assistant_shortcut: "Ctrl+Shift+J".into(),
            open_at_login: false,
            background_at_login: false,
            comment_attention: false,
            comment_banners: true,
            start_page: Startup::default(),
            tab_page: DefaultDestination::default(),
            remember_last_page: true,
            last_page: None,
            saved_tabs: Default::default(),
            ai_approvals: Default::default(),
            sidebar_layouts: Default::default(),
        }
    }
}

impl DevicePreferences {
    fn path() -> std::path::PathBuf {
        crate::store::config_directory().join("desktop-preferences.json")
    }

    pub(super) fn load() -> Self {
        let path = Self::path();
        let stored = crate::store::read_json::<Self>(&path).or_else(|error| {
            let legacy = crate::store::data_directory().join("desktop-preferences.json");
            if error.kind() == std::io::ErrorKind::NotFound && path != legacy {
                crate::store::read_json(&legacy)
            } else {
                Err(error)
            }
        });
        let preferences: Self = match stored {
            Ok(mut preferences) => {
                preferences
                    .dictionaries
                    .migrate_default_for_language(&preferences.language);
                preferences
            }
            Err(error) => {
                if error.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(%error, "could not read desktop preferences");
                }
                Self::default()
            }
        };
        preferences
    }

    pub(super) fn save(&self) -> std::io::Result<()> {
        crate::store::write_json(&Self::path(), self)
    }

    pub(super) fn landing(
        &self,
        workspace: &Workspace,
        current: Option<&str>,
        startup: bool,
        history_key: Option<&str>,
    ) -> DesktopLanding {
        let legacy = self
            .last_page
            .as_ref()
            .filter(|(id, _)| self.remember_last_page && Some(id.as_str()) == history_key)
            .map(|(_, page)| page.as_str());
        let saved = history_key
            .filter(|_| self.remember_last_page)
            .and_then(|key| self.saved_tabs.get(key));
        let last = current
            .or_else(|| {
                saved
                    .and_then(|tabs| tabs.pages.get(tabs.active))
                    .map(String::as_str)
            })
            .or(legacy);
        let legacy_tabs = legacy.map(|page| SavedTabs {
            pages: vec![page.to_owned()],
            active: 0,
        });
        desktop_landing(
            workspace,
            self.tab_page,
            saved
                .or(legacy_tabs.as_ref())
                .filter(|_| startup && self.start_page == Startup::RestoreTabs),
            last,
        )
    }
}
