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
pub(super) enum StartPage {
    #[default]
    WorkspaceHome,
    LastVisited,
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
    pub comment_attention: bool,
    pub comment_banners: bool,
    pub start_page: StartPage,
    pub tab_page: StartPage,
    pub remember_last_page: bool,
    pub last_page: Option<(String, String)>,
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
            comment_attention: false,
            comment_banners: true,
            start_page: StartPage::default(),
            tab_page: StartPage::default(),
            remember_last_page: true,
            last_page: None,
            sidebar_layouts: Default::default(),
        }
    }
}

impl DevicePreferences {
    pub(super) fn load() -> Self {
        let path = crate::store::data_path().with_file_name("desktop-preferences.json");
        let preferences: Self = match crate::store::read_json::<Self>(&path) {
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
        let path = crate::store::data_path().with_file_name("desktop-preferences.json");
        crate::store::write_json(&path, self)
    }

    pub(super) fn default_page(&self, workspace: &Workspace, current: Option<&str>) -> String {
        let previous_run = self
            .last_page
            .as_ref()
            .filter(|(id, _)| self.remember_last_page && *id == workspace.settings.id)
            .map(|(_, page)| page.as_str());
        let last_visited = match current {
            Some(page) if self.tab_page == StartPage::LastVisited => Some(page),
            None if self.start_page == StartPage::LastVisited => previous_run,
            _ => None,
        };
        [last_visited, workspace.settings.landing_page.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(|id| workspace.page(id))
            .chain(workspace.pages.iter())
            .find(|page| !page.archived && !page.trashed)
            .map(|page| page.id.clone())
            .unwrap_or_default()
    }
}
