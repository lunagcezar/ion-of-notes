//! Workspace-level settings persisted with the workspace document.

use serde::{Deserialize, Serialize};

fn default_id() -> String {
    "local-workspace".to_string()
}

fn default_icon() -> String {
    "N".to_string()
}

fn default_true() -> bool {
    true
}

/// How numeric values group thousands and mark the decimal separator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NumberFormat {
    #[default]
    Automatic,
    DotThousands,
    CommaThousands,
}

/// How timestamps show the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimeFormat {
    #[default]
    Hour24,
    Hour12,
}

/// How a sidebar section gets its contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarSectionSource {
    #[default]
    Custom,
    Favorites,
    Private,
    Shared,
}

/// How a page shortcut opens its target.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutOpen {
    #[default]
    FullPage,
    SidePeek,
    CenterPeek,
}

/// One shortcut inside a custom sidebar section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarShortcut {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub page_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub open_in: ShortcutOpen,
    #[serde(default)]
    pub settings_panel: Option<String>,
}

/// One sidebar section (a group inside a tab).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarSection {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub source: SidebarSectionSource,
    #[serde(default)]
    pub shortcuts: Vec<SidebarShortcut>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default = "default_tab_id")]
    pub tab: String,
    #[serde(default)]
    pub entry_limit: Option<usize>,
}

fn default_tab_id() -> String {
    "workspace".to_string()
}

/// One sidebar tab: a named group of sections and shortcuts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarTab {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub preset_id: Option<String>,
}

/// The persisted sidebar layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarLayout {
    #[serde(default = "default_tabs")]
    pub tabs: Vec<SidebarTab>,
    #[serde(default = "default_tab_id")]
    pub active_tab: String,
    #[serde(default)]
    pub sections: Vec<SidebarSection>,
    #[serde(default)]
    pub shortcuts_initialized: bool,
}

fn default_tabs() -> Vec<SidebarTab> {
    vec![SidebarTab {
        id: "workspace".to_string(),
        title: "Home".to_string(),
        icon: None,
        preset_id: None,
    }]
}

impl Default for SidebarLayout {
    fn default() -> Self {
        Self {
            tabs: default_tabs(),
            shortcuts_initialized: false,
            active_tab: "workspace".to_string(),
            sections: vec![
                SidebarSection {
                    id: "favorites".to_string(),
                    title: "Favorites".to_string(),
                    source: SidebarSectionSource::Favorites,
                    shortcuts: Vec::new(),
                    hidden: false,
                    tab: "workspace".to_string(),
                    entry_limit: None,
                },
                SidebarSection {
                    id: "private".to_string(),
                    title: "Private".to_string(),
                    source: SidebarSectionSource::Private,
                    shortcuts: Vec::new(),
                    hidden: false,
                    tab: "workspace".to_string(),
                    entry_limit: None,
                },
            ],
        }
    }
}

/// A workspace-published template. Applying it copies its layout into a personal tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarPreset {
    pub id: String,
    pub is_default: bool,
    pub layout: SidebarLayout,
}

impl Default for SidebarPreset {
    fn default() -> Self {
        Self::new()
    }
}

impl SidebarPreset {
    pub fn new() -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        Self {
            layout: SidebarLayout {
                tabs: vec![SidebarTab {
                    id: id.clone(),
                    title: "New preset".to_owned(),
                    icon: None,
                    preset_id: None,
                }],
                active_tab: id.clone(),
                sections: Vec::new(),
                shortcuts_initialized: true,
            },
            id,
            is_default: false,
        }
    }

    pub fn tab(&self) -> Option<&SidebarTab> {
        self.layout.tabs.iter().find(|tab| tab.id == self.id)
    }

    /// Clone this preset into a new unsaved draft with a fresh id and title.
    pub fn duplicate(&self, title: String) -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        let old_id = self.id.clone();
        let mut layout = self.layout.clone();
        if let Some(tab) = layout.tabs.iter_mut().find(|tab| tab.id == old_id) {
            tab.id.clone_from(&id);
            tab.preset_id = None;
            tab.title = title;
        }
        if layout.active_tab == old_id {
            layout.active_tab.clone_from(&id);
        }
        let shortcuts = format!("shortcuts-{old_id}");
        let new_shortcuts = format!("shortcuts-{id}");
        for section in &mut layout.sections {
            if section.tab == old_id {
                section.tab.clone_from(&id);
            }
            if section.id == shortcuts {
                section.id.clone_from(&new_shortcuts);
            }
        }
        Self {
            id,
            is_default: false,
            layout,
        }
    }

    /// Whether this draft differs from the saved preset, or from the fresh
    /// editor baseline when it has never been saved.
    pub fn is_dirty(&self, saved: Option<&Self>) -> bool {
        if let Some(saved) = saved {
            return saved != self;
        }
        let baseline = Self {
            id: self.id.clone(),
            is_default: false,
            layout: SidebarLayout {
                tabs: vec![SidebarTab {
                    id: self.id.clone(),
                    title: "New preset".to_owned(),
                    icon: None,
                    preset_id: None,
                }],
                active_tab: self.id.clone(),
                sections: Vec::new(),
                shortcuts_initialized: true,
            },
        };
        &baseline != self
    }
}

impl SidebarLayout {
    pub fn with_presets(legacy: &Self, presets: &[SidebarPreset]) -> Self {
        let mut layout = legacy.clone();
        if let Some(home) = layout
            .tabs
            .iter_mut()
            .find(|tab| tab.id == "workspace" && tab.title == "Workspace")
        {
            home.title = "Home".to_owned();
        }
        let active = layout.active_tab.clone();
        for preset in presets.iter().filter(|preset| preset.is_default) {
            layout.add_preset(preset);
        }
        layout.switch_tab(&active);
        layout
    }

    pub fn add_preset(&mut self, preset: &SidebarPreset) -> bool {
        if self
            .tabs
            .iter()
            .any(|tab| tab.preset_id.as_deref() == Some(&preset.id))
        {
            return false;
        }
        let Some(template) = preset.tab() else {
            return false;
        };
        let id = uuid::Uuid::new_v4().to_string();
        self.tabs.push(SidebarTab {
            id: id.clone(),
            title: template.title.clone(),
            icon: template.icon.clone(),
            preset_id: Some(preset.id.clone()),
        });
        self.copy_tab_sections(&preset.layout, &template.id, &id);
        self.active_tab = id;
        true
    }

    pub fn reset_preset_tab(&mut self, id: &str, preset: &SidebarPreset) -> bool {
        let Some(template) = preset.tab() else {
            return false;
        };
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id && tab.preset_id.as_deref() == Some(&preset.id))
        else {
            return false;
        };
        tab.title.clone_from(&template.title);
        tab.icon.clone_from(&template.icon);
        self.sections.retain(|section| section.tab != id);
        self.copy_tab_sections(&preset.layout, &template.id, id);
        true
    }

    pub fn restore_home_tab(&mut self) -> bool {
        let id = default_tab_id();
        if self.tabs.iter().any(|tab| tab.id == id) {
            return false;
        }
        let mut home = Self::default();
        if self.shortcuts_initialized {
            home.initialize_shortcuts();
        }
        self.copy_tab_sections(&home, &id, &id);
        self.tabs.splice(0..0, home.tabs);
        self.active_tab = id;
        true
    }

    fn copy_tab_sections(&mut self, source: &Self, source_tab: &str, destination: &str) {
        let shortcuts = format!("shortcuts-{source_tab}");
        self.sections.extend(
            source
                .sections
                .iter()
                .filter(|section| section.tab == source_tab)
                .cloned()
                .map(|mut section| {
                    section.id = if section.id == shortcuts {
                        format!("shortcuts-{destination}")
                    } else {
                        uuid::Uuid::new_v4().to_string()
                    };
                    section.tab = destination.to_owned();
                    section
                }),
        );
    }

    pub fn visible_sections(&self) -> impl Iterator<Item = &SidebarSection> {
        self.sections
            .iter()
            .filter(|section| !section.hidden && section.tab == self.active_tab)
    }

    pub fn section_mut(&mut self, id: &str) -> Option<&mut SidebarSection> {
        self.sections.iter_mut().find(|section| section.id == id)
    }

    pub fn add_tab(&mut self) {
        let mut number = self.tabs.len();
        while self
            .tabs
            .iter()
            .any(|tab| tab.id == format!("tab-{number}"))
        {
            number += 1;
        }
        let id = format!("tab-{number}");
        let title = "New tab".to_owned();
        self.tabs.push(SidebarTab {
            id: id.clone(),
            title,
            icon: None,
            preset_id: None,
        });
        self.active_tab = id;
    }

    pub fn initialize_shortcuts(&mut self) {
        if self.shortcuts_initialized {
            return;
        }
        let active = std::mem::replace(&mut self.active_tab, default_tab_id());
        if !self.tabs.iter().any(|tab| tab.id == self.active_tab) {
            self.active_tab.clone_from(&active);
        }
        let tab = self.active_tab.clone();
        let section = format!("shortcuts-{tab}");
        let index = self.sections.iter().position(|item| item.id == section);
        if index.is_none() {
            self.sections.insert(
                0,
                SidebarSection {
                    id: section.clone(),
                    title: "Shortcuts".to_owned(),
                    source: SidebarSectionSource::Custom,
                    shortcuts: Vec::new(),
                    hidden: false,
                    tab: tab.clone(),
                    entry_limit: None,
                },
            );
        }
        for (target, label) in [
            ("nav:home", "Home"),
            ("nav:library", "Library"),
            ("nav:settings", "Settings"),
        ] {
            if !self
                .sections
                .iter()
                .filter(|item| item.tab == tab)
                .flat_map(|item| &item.shortcuts)
                .any(|item| item.page_id == target)
                && let Some(destination) = self.section_mut(&section)
            {
                destination.shortcuts.push(SidebarShortcut {
                    id: target.to_owned(),
                    page_id: target.to_owned(),
                    label: label.to_owned(),
                    hidden: false,
                    open_in: ShortcutOpen::default(),
                    settings_panel: None,
                });
            }
        }
        self.active_tab = active;
        self.shortcuts_initialized = true;
    }

    pub fn move_to_tab(&mut self, section: &str, shortcut: Option<&str>, tab: Option<&str>) {
        if !self.sections.iter().any(|item| {
            item.id == section
                && shortcut.is_none_or(|id| item.shortcuts.iter().any(|item| item.id == id))
        }) {
            return;
        }
        let tab = match tab {
            Some(id) if self.tabs.iter().any(|tab| tab.id == id) => id.to_owned(),
            Some(_) => return,
            None => {
                let active = self.active_tab.clone();
                self.add_tab();
                std::mem::replace(&mut self.active_tab, active)
            }
        };
        if let Some(shortcut) = shortcut {
            let destination = format!("shortcuts-{tab}");
            if !self.sections.iter().any(|item| item.id == destination) {
                self.sections.insert(
                    0,
                    SidebarSection {
                        id: destination.clone(),
                        title: "Shortcuts".to_owned(),
                        source: SidebarSectionSource::Custom,
                        shortcuts: Vec::new(),
                        hidden: false,
                        tab,
                        entry_limit: None,
                    },
                );
            }
            self.move_shortcut(section, shortcut, &destination, None);
        } else if let Some(section) = self.section_mut(section) {
            section.tab = tab;
        }
    }

    pub fn switch_tab(&mut self, id: &str) -> bool {
        if self.tabs.iter().any(|tab| tab.id == id) {
            self.active_tab = id.to_string();
            true
        } else {
            false
        }
    }

    pub fn remove_tab(&mut self, id: &str) -> bool {
        if self.tabs.len() <= 1 {
            return false;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        self.tabs.remove(index);
        self.sections.retain(|section| section.tab != id);
        if self.active_tab == id
            && let Some(first) = self.tabs.first()
        {
            self.active_tab = first.id.clone();
        }
        true
    }

    /// Add a shortcut to the first custom section in the active tab, creating
    /// a Shortcuts section when none exists yet.
    pub fn add_shortcut(&mut self, page_id: &str, label: &str) {
        let tab = self.active_tab.clone();
        let index = self.sections.iter().position(|section| {
            section.tab == tab
                && section.source == SidebarSectionSource::Custom
                && (!self.shortcuts_initialized || section.id == format!("shortcuts-{tab}"))
        });
        let index = index.unwrap_or_else(|| {
            self.sections.push(SidebarSection {
                id: format!("shortcuts-{tab}"),
                title: "Shortcuts".to_string(),
                source: SidebarSectionSource::Custom,
                shortcuts: Vec::new(),
                hidden: false,
                tab: tab.clone(),
                entry_limit: None,
            });
            self.sections.len() - 1
        });
        let section = &mut self.sections[index];
        if section.shortcuts.iter().any(|item| item.page_id == page_id) {
            return;
        }
        let mut number = section.shortcuts.len();
        while section
            .shortcuts
            .iter()
            .any(|item| item.id == format!("{page_id}-{number}"))
        {
            number += 1;
        }
        section.shortcuts.push(SidebarShortcut {
            id: format!("{page_id}-{number}"),
            page_id: page_id.to_string(),
            label: label.to_string(),
            hidden: false,
            open_in: ShortcutOpen::default(),
            settings_panel: None,
        });
    }

    pub fn add_section(&mut self, title: &str, source: SidebarSectionSource) {
        if self.has_section(title, source) {
            return;
        }
        let mut number = self.sections.len();
        while self
            .sections
            .iter()
            .any(|section| section.id == format!("section-{number}"))
        {
            number += 1;
        }
        let id = format!("section-{number}");
        let tab = self.active_tab.clone();
        self.sections.push(SidebarSection {
            id,
            title: title.to_string(),
            source,
            shortcuts: Vec::new(),
            hidden: false,
            tab,
            entry_limit: None,
        });
    }

    /// Whether the active tab already contains this named or built-in section.
    pub fn has_section(&self, title: &str, source: SidebarSectionSource) -> bool {
        self.sections.iter().any(|section| {
            section.tab == self.active_tab
                && (section.title.eq_ignore_ascii_case(title)
                    || (source != SidebarSectionSource::Custom && section.source == source))
        })
    }

    /// Move a section to `index` in the persisted section list.
    pub fn move_section(&mut self, id: &str, index: usize) {
        let Some(position) = self.sections.iter().position(|section| section.id == id) else {
            return;
        };
        let section = self.sections.remove(position);
        let target = index.min(self.sections.len());
        self.sections.insert(target, section);
    }

    /// Move a shortcut to another section, or reorder it inside one section.
    /// `index` is the target position inside `to`; `None` appends.
    pub fn move_shortcut(&mut self, from: &str, shortcut_id: &str, to: &str, index: Option<usize>) {
        if !self.sections.iter().any(|section| section.id == to) {
            return;
        }
        let Some(mut shortcut) = self.section_mut(from).and_then(|section| {
            let index = section
                .shortcuts
                .iter()
                .position(|item| item.id == shortcut_id)?;
            Some(section.shortcuts.remove(index))
        }) else {
            return;
        };
        let Some(section) = self.section_mut(to) else {
            return;
        };
        if section.shortcuts.iter().any(|item| item.id == shortcut.id) {
            shortcut.id = uuid::Uuid::new_v4().to_string();
        }
        let target = index.unwrap_or(section.shortcuts.len());
        let target = target.min(section.shortcuts.len());
        section.shortcuts.insert(target, shortcut);
    }
}

/// Whether workspace content is stored as conventional plaintext or as
/// client-encrypted E2EE documents (spec 606).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceContentMode {
    #[default]
    Conventional,
    E2ee,
}

impl WorkspaceContentMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Conventional => "conventional",
            Self::E2ee => "e2ee",
        }
    }
}

/// Settings shown in the General / Sidebar / People / Offline pages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSettings {
    #[serde(default = "default_id")]
    pub id: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    #[serde(default)]
    pub landing_page: Option<String>,
    #[serde(default)]
    pub allowed_domains: Vec<String>,
    #[serde(default = "default_true")]
    pub allow_workspace_digest: bool,
    #[serde(default = "default_true")]
    pub allow_page_update_digest: bool,
    #[serde(default)]
    pub groups: Vec<WorkspaceGroup>,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub workspace_purpose: Option<String>,
    #[serde(default = "default_true")]
    pub sidebar_library: bool,
    #[serde(default = "default_true")]
    pub sidebar_settings: bool,
    #[serde(default = "default_true")]
    pub sidebar_inbox: bool,
    #[serde(default = "default_true")]
    pub sidebar_favorites: bool,
    #[serde(default = "default_true")]
    pub sidebar_private: bool,
    #[serde(default = "default_true")]
    pub sidebar_invite: bool,
    #[serde(default = "default_true")]
    pub sidebar_customize: bool,
    #[serde(default)]
    pub show_other_apps: bool,
    #[serde(default)]
    pub analytics: bool,
    #[serde(default)]
    pub offline_auto_download: bool,
    #[serde(default = "default_true")]
    pub people_directory: bool,
    #[serde(default = "default_true")]
    pub recent_activity: bool,
    #[serde(default = "default_true")]
    pub hover_cards: bool,
    #[serde(default)]
    pub number_format: NumberFormat,
    #[serde(default)]
    pub time_format: TimeFormat,
    #[serde(default)]
    pub sidebar_layout: SidebarLayout,
    #[serde(default)]
    pub sidebar_presets: Vec<SidebarPreset>,
    /// Workspace-owned custom templates (spec-358).
    #[serde(default)]
    pub custom_templates: Vec<CustomTemplate>,
    /// Conventional plaintext vs optional E2EE content mode (spec 606).
    #[serde(default)]
    pub content_mode: WorkspaceContentMode,
}

/// A workspace-scoped page template captured from an existing page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTemplate {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub created_at: String,
    pub page: crate::Page,
}

impl CustomTemplate {
    /// Build a fresh page from this template, giving every block a new id.
    pub fn apply(&self, id: String) -> crate::Page {
        fn reid(blocks: &mut [crate::Block], parent: Option<&str>) {
            for block in blocks {
                let new_id = format!("blk-{}", uuid::Uuid::new_v4());
                block.id = new_id.clone();
                block.parent_block = parent.map(str::to_string);
                block.created_time.clear();
                block.last_edited_time.clear();
                block.created_by = None;
                block.last_edited_by = None;
                reid(&mut block.children, Some(&new_id));
            }
        }
        let mut page = self.page.clone();
        page.id = id;
        page.parent = None;
        page.favorite = false;
        page.locked = false;
        page.archived = false;
        page.trashed = false;
        page.cover = None;
        page.cover_design = None;
        page.comments.clear();
        reid(&mut page.blocks, None);
        page
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.is_empty()
            || self.name.to_lowercase().contains(&query)
            || self.description.to_lowercase().contains(&query)
            || self.page.title.to_lowercase().contains(&query)
    }
}

impl Default for WorkspaceSettings {
    fn default() -> Self {
        Self {
            id: default_id(),
            icon: default_icon(),
            landing_page: None,
            allowed_domains: Vec::new(),
            allow_workspace_digest: true,
            allow_page_update_digest: true,
            groups: Vec::new(),
            onboarding_completed: false,
            workspace_purpose: None,
            sidebar_library: true,
            sidebar_settings: true,
            sidebar_inbox: true,
            sidebar_favorites: true,
            sidebar_private: true,
            sidebar_invite: true,
            sidebar_customize: true,
            show_other_apps: false,
            analytics: false,
            offline_auto_download: false,
            people_directory: true,
            recent_activity: true,
            hover_cards: true,
            number_format: NumberFormat::Automatic,
            time_format: TimeFormat::Hour24,
            sidebar_layout: SidebarLayout::default(),
            sidebar_presets: Vec::new(),
            custom_templates: Vec::new(),
            content_mode: WorkspaceContentMode::Conventional,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceGroup {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub members: Vec<String>,
}

impl WorkspaceSettings {
    pub fn allows_registration(&self, email: &str) -> bool {
        self.allowed_domains.is_empty()
            || email.rsplit_once('@').is_some_and(|(_, domain)| {
                self.allowed_domains
                    .iter()
                    .any(|allowed| allowed.trim().eq_ignore_ascii_case(domain))
            })
    }
}

/// Normalize a domain typed into the workspace access settings.
pub fn normalize_email_domain(value: &str) -> Option<String> {
    let value = value.trim();
    let valid = value.len() <= 253
        && value.contains('.')
        && value.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == b'-')
        });
    valid.then(|| value.to_ascii_lowercase())
}
