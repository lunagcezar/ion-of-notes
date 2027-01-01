//! Command family: settings.

use crate::i18n;
use crate::model::{SidebarLayout, SidebarPreset};

use super::super::app::IonOfNotesApp;
use super::super::commands::{Command, SidebarCmd, WorkspaceDialogMode};
use super::super::spellcheck::DictionaryAction;
use crate::spelling::{DictionarySource, SpellChecker};
impl IonOfNotesApp {
    fn can_manage_sidebar_presets(&self) -> bool {
        self.roster_role() == Some(crate::collab::Role::Owner)
    }

    fn sidebar_profile_key(&self) -> Option<String> {
        let workspace = &self.workspace.settings.id;
        if !self.remote.is_remote() {
            return Some(format!("local:{workspace}"));
        }
        self.account
            .view
            .profile
            .as_ref()
            .map(|profile| format!("remote:{workspace}:{}", profile.user_id))
    }

    pub(in crate::ui) fn personal_sidebar_layout(&self) -> &SidebarLayout {
        self.sidebar_profile_key()
            .and_then(|key| self.settings.device.sidebar_layouts.get(&key))
            .unwrap_or(&self.workspace.settings.sidebar_layout)
    }

    pub(in crate::ui) fn ensure_personal_sidebar(&mut self) {
        let Some(key) = self.sidebar_profile_key() else {
            return;
        };
        if self.settings.device.sidebar_layouts.contains_key(&key) {
            return;
        }
        let layout = SidebarLayout::with_presets(
            &self.workspace.settings.sidebar_layout,
            &self.workspace.settings.sidebar_presets,
        );
        self.settings.device.sidebar_layouts.insert(key, layout);
        self.save_sidebar_preferences();
    }

    fn save_sidebar_preferences(&mut self) {
        if self.screenshot.is_none()
            && let Err(error) = self.settings.device.save()
        {
            self.settings.status = Some(format!("Could not save sidebar preferences. {error}"));
        }
    }

    fn personal_sidebar_mut(&mut self) -> Option<&mut SidebarLayout> {
        let key = self.sidebar_profile_key()?;
        self.ensure_personal_sidebar();
        self.settings.device.sidebar_layouts.get_mut(&key)
    }

    fn edited_sidebar_mut(&mut self) -> Option<&mut SidebarLayout> {
        if self.settings.open && self.settings.page == "Sidebar" && self.sidebar_preset.is_some() {
            if !self.can_manage_sidebar_presets() {
                return None;
            }
            return self
                .sidebar_preset
                .as_mut()
                .map(|preset| &mut preset.layout);
        }
        self.personal_sidebar_mut()
    }

    fn edit_sidebar(&mut self, edit: impl FnOnce(&mut SidebarLayout)) {
        let editing_preset =
            self.settings.open && self.settings.page == "Sidebar" && self.sidebar_preset.is_some();
        if let Some(layout) = self.edited_sidebar_mut() {
            edit(layout);
            if !editing_preset {
                self.save_sidebar_preferences();
            }
        }
    }

    fn edit_personal_tabs(&mut self, edit: impl FnOnce(&mut SidebarLayout)) {
        if let Some(layout) = self.personal_sidebar_mut() {
            edit(layout);
            self.save_sidebar_preferences();
        }
    }

    fn add_sidebar_page_shortcut(&mut self) {
        let draft = crate::model::PageDraft {
            title: "Untitled".to_owned(),
            icon: String::new(),
            parent: None,
        };
        if self.remote.is_remote() && self.dispatch_create_sidebar_page(draft.clone()) {
            return;
        }
        match self.session.client_mut().create_page(&draft) {
            Ok(page) => self.finish_created_sidebar_shortcut(page),
            Err(error) => self.page_status = Some(error.to_string()),
        }
    }

    pub(super) fn finish_created_sidebar_shortcut(&mut self, page: crate::model::Page) {
        let page_id = page.id.clone();
        let title = page.title.clone();
        self.edit_sidebar(|layout| layout.add_shortcut(&page_id, &title));
        self.pending_reload = true;
    }

    pub(super) fn apply_settings(&mut self, command: Command) {
        match command {
            // ---- Settings / help / window ------------------------------
            Command::SetSettingsPage(page) => {
                self.settings.page = page.clone();
                self.settings.status = None;
                if page != "Sidebar" {
                    self.sidebar_preset = None;
                }
                self.sidebar_menu = None;
                if page == "People" || page == "Sidebar" {
                    self.refresh_members();
                }
            }
            Command::Account(action) => self.start_account_action(action),
            Command::PickAccountAvatar => self.pick_account_avatar(),
            Command::SetAccountName(name) => self.account.view.name = name,
            Command::ConfirmAccountDeletion(open) => {
                self.account.view.confirm_open = open;
                self.account.view.confirmation.clear();
                self.account.view.error = None;
            }
            Command::SetAccountConfirmation(email) => {
                self.account.view.confirmation = email;
            }
            Command::SetSettingsQuery(query) => self.settings.query = query,
            Command::SetSettingsStatus(message) => self.settings.status = Some(message),
            Command::ImportWorkspace(source) => self.start_import(source),
            Command::PickWorkspaceIcon { dialog } => {
                use crate::ui::image_asset;
                if let Some(path) = image_asset::pick_file() {
                    match image_asset::read_file(&path, image_asset::EMOJI_DIMENSION) {
                        Ok(image) => {
                            let name = image_asset::next_media_name(
                                &self.workspace,
                                None,
                                image.mime,
                                &[],
                            );
                            let asset = image_asset::asset_from_image(
                                name,
                                crate::model::ImageAssetKind::WorkspaceIcon,
                                image,
                            );
                            let icon = format!("asset:{}", asset.id);
                            if dialog {
                                self.workspace_icon = icon;
                                self.workspace_icon_asset = Some(std::sync::Arc::new(asset));
                                self.page_status = None;
                            } else {
                                self.workspace.settings.icon = icon;
                                self.workspace.upsert_asset(asset);
                                self.settings.status = None;
                            }
                        }
                        Err(error) if dialog => self.page_status = Some(error),
                        Err(error) => self.settings.status = Some(error),
                    }
                }
            }
            Command::CreateLandingPage => {
                let draft = crate::model::PageDraft {
                    title: "Landing page".to_string(),
                    icon: String::new(),
                    parent: None,
                };
                match self.session.client_mut().create_page(&draft) {
                    Ok(page) => {
                        let id = page.id.clone();
                        if self.workspace.add_page(page.clone()).is_ok() {
                            let _ = self.last_committed.add_page(page);
                            self.workspace.settings.landing_page = Some(id);
                            self.apply_confirmed_local_revision();
                        }
                    }
                    Err(error) => self.settings.status = Some(error.to_string()),
                }
            }
            Command::ExportWorkspace => {
                #[cfg(target_os = "android")]
                let folder = crate::android::external_files_dir().map(std::path::PathBuf::from);
                #[cfg(not(target_os = "android"))]
                let folder = super::super::platform::pick_folder("Choose export destination");
                if let Some(folder) = folder {
                    self.settings.status =
                        Some(match write_workspace_export(&self.workspace, &folder) {
                            Ok(path) => {
                                format!("Workspace content exported to {}.", path.display())
                            }
                            Err(error) => format!("Workspace export failed: {error}"),
                        });
                }
            }
            Command::ExportMembers => match self.session.client_mut().export_tree() {
                Ok(files) => {
                    let count = files
                        .iter()
                        .filter(|file| file.path.starts_with("People"))
                        .count();
                    self.settings.status = Some(i18n::t_count("exported_people_files", count));
                }
                Err(error) => self.settings.status = Some(error.to_string()),
            },
            Command::SetDevicePreferences(device) => self.set_device_preferences(device),
            Command::Dictionary(action) => self.apply_dictionary(action),
            Command::PreviewNotification => self.notifications.preview(),
            Command::DismissNotification => self.notifications.dismiss(),
            Command::OpenShortcuts => {
                self.close_overlays();
                self.shortcuts_open = true;
            }
            Command::CloseShortcuts => self.shortcuts_open = false,
            Command::ZoomIn => {
                self.settings.zoom = (self.settings.zoom + 0.1).min(1.6);
                self.settings.zoom_dirty = true;
            }
            Command::ZoomOut => {
                self.settings.zoom = (self.settings.zoom - 0.1).max(0.7);
                self.settings.zoom_dirty = true;
            }
            Command::ZoomReset => {
                self.settings.zoom = 1.0;
                self.settings.zoom_dirty = true;
            }
            Command::ToggleWorkspaceMenu => {
                let open = !self.workspace_menu_open;
                self.close_overlays();
                self.workspace_menu_open = open;
            }
            Command::CloseWorkspaceMenu => self.workspace_menu_open = false,
            Command::SetSidebarCustomize(on) => {
                if on {
                    self.edit_personal_tabs(SidebarLayout::initialize_shortcuts);
                }
                self.sidebar_customize = on;
                self.sidebar_menu = None;
            }
            Command::OpenSidebarMenu(menu) => {
                self.sidebar_menu = (self.sidebar_menu.as_ref() != Some(&menu)).then_some(menu);
            }
            Command::CloseSidebarMenu => self.sidebar_menu = None,
            Command::AddSidebarShortcut(page, label) => {
                self.edit_sidebar(|layout| layout.add_shortcut(&page, &label));
            }
            Command::AddSidebarPageShortcut => self.add_sidebar_page_shortcut(),
            Command::AddSidebarSection(title, source) => {
                self.edit_sidebar(|layout| layout.add_section(&title, source));
            }
            Command::RemoveSidebarSection(id) => {
                self.edit_sidebar(|layout| layout.sections.retain(|section| section.id != id));
            }
            Command::RenameSidebarSection(id, title) => self.edit_sidebar(|layout| {
                if let Some(section) = layout.section_mut(&id) {
                    section.title = title;
                }
            }),
            Command::RemoveSidebarShortcut(section, id) => self.edit_sidebar(|layout| {
                if let Some(section) = layout.section_mut(&section) {
                    section.shortcuts.retain(|item| item.id != id);
                }
            }),
            Command::RenameSidebarShortcut(section, id, title) => self.edit_sidebar(|layout| {
                if let Some(shortcut) = sidebar_shortcut_mut(layout, &section, &id) {
                    shortcut.label = title;
                }
            }),
            Command::Sidebar(SidebarCmd::ToggleSectionHidden(id)) => self.edit_sidebar(|layout| {
                if let Some(section) = layout.section_mut(&id) {
                    section.hidden = !section.hidden;
                }
            }),
            Command::Sidebar(SidebarCmd::ToggleShortcutHidden(section, id)) => {
                self.edit_sidebar(|layout| {
                    if let Some(shortcut) = sidebar_shortcut_mut(layout, &section, &id) {
                        shortcut.hidden = !shortcut.hidden;
                    }
                })
            }
            Command::Sidebar(SidebarCmd::MoveToTab(section, shortcut, tab)) => {
                self.edit_personal_tabs(|layout| {
                    layout.move_to_tab(&section, shortcut.as_deref(), tab.as_deref())
                });
            }
            Command::Sidebar(SidebarCmd::SectionLimit(section, limit)) => {
                self.edit_sidebar(|layout| {
                    if let Some(section) = layout.section_mut(&section) {
                        section.entry_limit = limit;
                    }
                })
            }
            Command::Sidebar(SidebarCmd::ShortcutOpen(section, id, mode)) => {
                self.edit_sidebar(|layout| {
                    if let Some(shortcut) = sidebar_shortcut_mut(layout, &section, &id) {
                        shortcut.open_in = mode;
                    }
                })
            }
            Command::Sidebar(SidebarCmd::ShortcutPanel(section, id, panel)) => {
                self.edit_sidebar(|layout| {
                    if let Some(shortcut) = sidebar_shortcut_mut(layout, &section, &id) {
                        shortcut.settings_panel = panel;
                    }
                })
            }
            Command::Sidebar(SidebarCmd::MoveSection(id, index)) => {
                self.edit_sidebar(|layout| layout.move_section(&id, index));
            }
            Command::Sidebar(SidebarCmd::MoveShortcut(from, id, to, index)) => {
                self.edit_sidebar(|layout| layout.move_shortcut(&from, &id, &to, index));
            }
            Command::Sidebar(SidebarCmd::SetShowExcluded(_)) => {}
            Command::Sidebar(SidebarCmd::AddTab) => {
                self.edit_personal_tabs(SidebarLayout::add_tab);
            }
            Command::Sidebar(SidebarCmd::SwitchTab(id)) => {
                self.edit_personal_tabs(|layout| {
                    layout.switch_tab(&id);
                });
            }
            Command::Sidebar(SidebarCmd::RemoveTab(id)) => {
                self.edit_personal_tabs(|layout| {
                    layout.remove_tab(&id);
                });
            }
            Command::Sidebar(SidebarCmd::RenameTab(id, title, icon)) => {
                self.edit_personal_tabs(|layout| {
                    if !title.trim().is_empty()
                        && let Some(tab) = layout.tabs.iter_mut().find(|tab| tab.id == id)
                    {
                        tab.title = title.trim().to_owned();
                        if tab.id != "workspace" {
                            tab.icon = icon;
                        }
                    }
                })
            }
            Command::Sidebar(SidebarCmd::RestoreHomeTab) => self.edit_personal_tabs(|layout| {
                layout.restore_home_tab();
            }),
            Command::Sidebar(SidebarCmd::ResetPresetTab(id)) => {
                let preset = self
                    .personal_sidebar_layout()
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .and_then(|tab| tab.preset_id.as_deref())
                    .and_then(|preset_id| {
                        self.workspace
                            .settings
                            .sidebar_presets
                            .iter()
                            .find(|preset| preset.id == preset_id)
                    })
                    .cloned();
                if let Some(preset) = preset {
                    self.edit_personal_tabs(|layout| {
                        layout.reset_preset_tab(&id, &preset);
                    });
                }
            }
            Command::Sidebar(SidebarCmd::AddPreset(id)) => {
                if let Some(preset) = self
                    .workspace
                    .settings
                    .sidebar_presets
                    .iter()
                    .find(|preset| preset.id == id)
                    .cloned()
                {
                    self.edit_personal_tabs(|layout| {
                        layout.add_preset(&preset);
                    });
                }
            }
            Command::Sidebar(SidebarCmd::EditPreset(id)) => {
                self.sidebar_menu = None;
                self.sidebar_preset = match id {
                    Some(id) => self
                        .workspace
                        .settings
                        .sidebar_presets
                        .iter()
                        .find(|preset| preset.id == id)
                        .cloned(),
                    None if self.can_manage_sidebar_presets() => Some(SidebarPreset::new()),
                    None => None,
                };
            }
            Command::Sidebar(SidebarCmd::DuplicatePreset) => {
                if self.can_manage_sidebar_presets() {
                    let source = self.sidebar_preset.clone().unwrap_or_else(|| {
                        let mut layout = SidebarLayout::default();
                        layout.initialize_shortcuts();
                        SidebarPreset {
                            id: "workspace".to_owned(),
                            is_default: true,
                            layout,
                        }
                    });
                    let title = source.tab().map_or("New preset", |tab| tab.title.as_str());
                    let copied_title =
                        i18n::t_arg("preset_copy_name", "title", &i18n::ui_text(title));
                    self.sidebar_preset = Some(source.duplicate(copied_title));
                    self.sidebar_menu = None;
                }
            }
            Command::Sidebar(SidebarCmd::DiscardPreset) => {
                self.sidebar_preset = None;
                self.sidebar_menu = None;
            }
            Command::Sidebar(SidebarCmd::SavePreset) => {
                self.sidebar_menu = None;
                if self.can_manage_sidebar_presets()
                    && self
                        .sidebar_preset
                        .as_ref()
                        .and_then(SidebarPreset::tab)
                        .is_some_and(|tab| !tab.title.trim().is_empty())
                    && let Some(preset) = self.sidebar_preset.take()
                {
                    let presets = &mut self.workspace.settings.sidebar_presets;
                    if let Some(saved) = presets.iter_mut().find(|saved| saved.id == preset.id) {
                        *saved = preset;
                    } else {
                        presets.push(preset);
                    }
                }
            }
            Command::Sidebar(SidebarCmd::DeletePreset(id)) => {
                if self.can_manage_sidebar_presets() {
                    self.workspace
                        .settings
                        .sidebar_presets
                        .retain(|preset| preset.id != id);
                    if self
                        .sidebar_preset
                        .as_ref()
                        .is_some_and(|preset| preset.id == id)
                    {
                        self.sidebar_preset = None;
                    }
                    self.sidebar_menu = None;
                }
            }
            Command::Sidebar(SidebarCmd::PresetName(name)) => {
                if let Some(tab) = self
                    .sidebar_preset
                    .as_mut()
                    .and_then(|preset| preset.layout.tabs.first_mut())
                {
                    tab.title = name;
                }
            }
            Command::Sidebar(SidebarCmd::PresetIcon(icon)) => {
                if let Some(tab) = self
                    .sidebar_preset
                    .as_mut()
                    .and_then(|preset| preset.layout.tabs.first_mut())
                {
                    tab.icon = icon;
                }
            }
            Command::Sidebar(SidebarCmd::PublishedPresetDefault(id, default)) => {
                if self.can_manage_sidebar_presets()
                    && let Some(preset) = self
                        .workspace
                        .settings
                        .sidebar_presets
                        .iter_mut()
                        .find(|preset| preset.id == id)
                {
                    preset.is_default = default;
                    if let Some(draft) = self.sidebar_preset.as_mut().filter(|draft| draft.id == id)
                    {
                        draft.is_default = default;
                    }
                }
            }
            Command::Sidebar(SidebarCmd::PresetDefault(default)) => {
                if let Some(preset) = &mut self.sidebar_preset {
                    preset.is_default = default;
                }
            }
            Command::Sidebar(SidebarCmd::ToggleNav(id)) => match id.as_str() {
                "library" => {
                    self.workspace.settings.sidebar_library =
                        !self.workspace.settings.sidebar_library;
                }
                "settings" => {
                    self.workspace.settings.sidebar_settings =
                        !self.workspace.settings.sidebar_settings;
                }
                "inbox" => {
                    self.workspace.settings.sidebar_inbox = !self.workspace.settings.sidebar_inbox;
                }
                _ => {}
            },
            Command::OpenWorkspaceCreate => {
                self.page_status = None;
                self.workspace_dialog = Some(WorkspaceDialogMode::Create);
                self.workspace_create_e2ee = false;
                self.workspace_name.clear();
                self.workspace_icon.clear();
                self.workspace_icon_asset = None;
                self.workspace_menu_open = false;
            }
            Command::OpenWorkspaceRename => {
                self.page_status = None;
                self.workspace_dialog = Some(WorkspaceDialogMode::Rename);
                self.workspace_name = self.workspace.name.clone();
                self.workspace_icon = self.workspace.settings.icon.clone();
                self.workspace_icon_asset = None;
                self.workspace_menu_open = false;
            }
            Command::CloseWorkspaceDialog => {
                self.workspace_dialog = None;
                self.workspace_create_e2ee = false;
                self.workspace_icon_asset = None;
            }
            Command::SetWorkspaceName(name) => self.workspace_name = name,
            Command::SetWorkspaceIcon(icon) => {
                self.workspace_icon = icon;
                self.workspace_icon_asset = None;
            }
            Command::ConfirmWorkspaceDialog => {
                let name = self.workspace_name.trim().to_string();
                let icon = self.workspace_icon.clone();
                let asset = self.workspace_icon_asset.as_deref().cloned();
                if !name.is_empty() {
                    use crate::ui::workspace_operation::CatalogChange;
                    if let Some(change) = match self.workspace_dialog {
                        Some(WorkspaceDialogMode::Create) => Some(CatalogChange::Create {
                            name,
                            icon,
                            asset,
                            e2ee: self.workspace_create_e2ee,
                            member_id: self.current_member_id(),
                            credential_store: std::sync::Arc::clone(&self.e2ee_store),
                        }),
                        Some(WorkspaceDialogMode::Rename) => {
                            Some(CatalogChange::Rename { name, icon, asset })
                        }
                        None => None,
                    } {
                        let queued = self.queue_catalog_change(change);
                        if queued && self.workspace_dialog == Some(WorkspaceDialogMode::Create) {
                            self.workspace_create_e2ee = false;
                        }
                    }
                }
            }
            Command::SwitchWorkspace(id) => {
                if self.activate_local_workspace(&id) {
                    self.workspace_menu_open = false;
                }
            }
            Command::DeleteWorkspace(id, confirmation) => {
                if !self.server.connected
                    && self.workspace.settings.id == id
                    && self.workspace.name == confirmation.trim()
                {
                    self.queue_catalog_change(
                        crate::ui::workspace_operation::CatalogChange::Delete(id),
                    );
                }
                self.workspace_menu_open = false;
            }
            Command::OpenAppMenu => {
                let open = !self.app_menu_open;
                self.close_overlays();
                self.app_menu_open = open;
            }
            Command::CloseAppMenu => self.app_menu_open = false,
            Command::ToggleComposeMenu => {
                let open = !self.compose_menu_open;
                self.close_overlays();
                self.compose_menu_open = open;
            }
            Command::CloseComposeMenu => self.compose_menu_open = false,
            Command::ToggleGridMenu => {
                let open = !self.grid_menu_open;
                self.close_overlays();
                self.grid_menu_open = open;
            }
            Command::CloseGridMenu => self.grid_menu_open = false,
            other => debug_assert!(false, "unexpected settings command: {other:?}"),
        }
    }

    pub(in crate::ui) fn set_device_preferences(
        &mut self,
        device: super::super::device_preferences::DevicePreferences,
    ) {
        if let Err(error) = self.commit_device_preferences(device, None) {
            self.settings.status = Some(error);
        }
    }

    fn commit_device_preferences(
        &mut self,
        device: super::super::device_preferences::DevicePreferences,
        spelling: Option<(SpellChecker, Option<String>)>,
    ) -> Result<(), String> {
        #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
        let login_changed = if self.screenshot.is_none() && self.launcher.is_some() {
            if device.command_shortcut != self.settings.device.command_shortcut
                || device.assistant_shortcut != self.settings.device.assistant_shortcut
            {
                let search = crate::ui::native_launcher::parse_shortcut(&device.command_shortcut)?;
                let assistant =
                    crate::ui::native_launcher::parse_shortcut(&device.assistant_shortcut)?;
                if search == assistant {
                    return Err(i18n::ui_text(
                        "Choose different shortcuts for search and the assistant.",
                    ));
                }
            }
            let changed = device.open_at_login != self.settings.device.open_at_login;
            if changed {
                crate::ui::autostart::set_enabled(device.open_at_login)
                    .map_err(|error| format!("Could not change login startup. {error}"))?;
            }
            changed
        } else {
            false
        };
        if self.screenshot.is_none()
            && let Err(error) = device.save()
        {
            #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
            if login_changed {
                let _ = crate::ui::autostart::set_enabled(self.settings.device.open_at_login);
            }
            return Err(format!("Could not save preferences. {error}"));
        }
        if device.language != self.settings.device.language {
            crate::i18n::set_locale(&device.language);
        }
        if device.dictionaries != self.settings.device.dictionaries {
            let (spelling, error) = spelling.unwrap_or_else(|| device.dictionaries.load());
            self.settings.spelling = std::sync::Arc::new(spelling);
            self.settings.spelling_error = error;
        }
        self.settings.theme_dirty = device.theme != self.settings.device.theme
            || device.high_contrast != self.settings.device.high_contrast;
        self.settings.device = device;
        self.settings.status = None;
        Ok(())
    }

    fn apply_dictionary(&mut self, action: DictionaryAction) {
        match action {
            DictionaryAction::Open => self.settings.dictionary_draft = Some(Default::default()),
            DictionaryAction::EditEntry(index) => {
                self.settings.dictionary_draft = self
                    .settings
                    .device
                    .dictionaries
                    .entries
                    .get(index)
                    .map(|entry| super::super::spellcheck::DictionaryDraft {
                        entry: Some(index),
                        name: entry.source.name.clone(),
                        code: entry.source.code.clone(),
                        aff: entry.source.aff.clone(),
                        dic: entry.source.dic.clone(),
                        error: None,
                    });
            }
            DictionaryAction::Remove(index) => {
                let mut device = self.settings.device.clone();
                if device.dictionaries.remove(index) {
                    self.set_device_preferences(device);
                }
            }
            DictionaryAction::SetBundledEnabled(locale, enabled) => {
                let mut device = self.settings.device.clone();
                if device.dictionaries.set_bundled_enabled(&locale, enabled) {
                    self.set_device_preferences(device);
                }
            }
            DictionaryAction::Close => self.settings.dictionary_draft = None,
            DictionaryAction::Edit(draft) => self.settings.dictionary_draft = Some(draft),
            DictionaryAction::Pick(file) => {
                if let Some(draft) = &mut self.settings.dictionary_draft
                    && let Some(path) = super::super::platform::pick_file(&[(
                        "Hunspell dictionary",
                        std::slice::from_ref(&file.extension()),
                    )])
                {
                    *file.path(draft) = path;
                    draft.error = None;
                }
            }
            DictionaryAction::Save(mut draft) => {
                let mut device = self.settings.device.clone();
                let result = DictionarySource::new(
                    &draft.name,
                    &draft.code,
                    draft.aff.clone(),
                    draft.dic.clone(),
                )
                .and_then(|source| match draft.entry {
                    Some(index) => device.dictionaries.replace(index, source),
                    None => device.dictionaries.import(source),
                })
                .and_then(|spelling| self.commit_device_preferences(device, Some(spelling)));
                self.settings.dictionary_draft = result.err().map(|error| {
                    draft.error = Some(error);
                    draft
                });
            }
        }
    }
}

fn write_workspace_export(
    workspace: &crate::model::Workspace,
    destination: &std::path::Path,
) -> std::io::Result<std::path::PathBuf> {
    use std::io::{Error, ErrorKind, Write};
    use std::path::{Component, Path};

    let files = crate::collab::export_workspace_content(workspace);
    let safe_paths: Vec<_> = files
        .iter()
        .map(|file| {
            // Export paths use slash as their sole separator. A component from a
            // workspace title must never be interpreted as a drive or traversal.
            if file.path.contains(['\\', ':'])
                || file
                    .path
                    .split('/')
                    .any(|name| name.is_empty() || name == "." || name == "..")
                || !Path::new(&file.path)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
            {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "A page or workspace name cannot be exported as a path",
                ));
            }
            Ok(file)
        })
        .collect::<std::io::Result<_>>()?;
    let base = destination.join("Workspace export");
    let output = if base.exists() {
        destination.join(format!("Workspace export {}", uuid::Uuid::new_v4()))
    } else {
        base
    };
    std::fs::create_dir(&output)?;
    for file in safe_paths {
        let path = output.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut handle = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        handle.write_all(file.content.as_bytes())?;
    }
    Ok(output)
}

fn sidebar_shortcut_mut<'a>(
    layout: &'a mut SidebarLayout,
    section: &str,
    id: &str,
) -> Option<&'a mut crate::model::SidebarShortcut> {
    layout
        .section_mut(section)?
        .shortcuts
        .iter_mut()
        .find(|item| item.id == id)
}
