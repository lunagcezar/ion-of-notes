//! Command family: settings.

use crate::i18n;

use super::super::app::NotionApp;
use super::super::commands::{Command, SidebarCmd, WorkspaceDialogMode};
use super::super::spellcheck::DictionaryAction;
use crate::spelling::{DictionarySource, SpellChecker};
impl NotionApp {
    pub(super) fn apply_settings(&mut self, command: Command) {
        match command {
            // ---- Settings / help / window ------------------------------
            Command::SetSettingsPage(page) => {
                self.settings.page = page.clone();
                self.settings.status = None;
                if page == "People" {
                    self.refresh_members();
                }
            }
            Command::Account(action) => self.start_account_action(action),
            Command::PickAccountAvatar => self.pick_account_avatar(),
            Command::SetAccountName(name) => self.settings.account.view.name = name,
            Command::ConfirmAccountDeletion(open) => {
                self.settings.account.view.confirm_open = open;
                self.settings.account.view.confirmation.clear();
                self.settings.account.view.error = None;
            }
            Command::SetAccountConfirmation(email) => {
                self.settings.account.view.confirmation = email;
            }
            Command::SetSettingsQuery(query) => self.settings.query = query,
            Command::SetSettingsStatus(message) => self.settings.status = Some(message),
            Command::ImportWorkspace(source) => self.start_import(source),
            Command::PickWorkspaceIcon => {
                use crate::ui::image_asset;
                if let Some(path) = image_asset::pick_file() {
                    match image_asset::read_file(&path, image_asset::EMOJI_DIMENSION) {
                        Ok(image) => {
                            let name = path
                                .file_stem()
                                .and_then(|name| name.to_str())
                                .unwrap_or("Workspace icon");
                            let asset = image_asset::asset_from_image(
                                name,
                                crate::model::ImageAssetKind::WorkspaceIcon,
                                image,
                            );
                            self.workspace.settings.icon = format!("asset:{}", asset.id);
                            self.workspace.upsert_asset(asset);
                            self.settings.status = None;
                        }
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
                match self.client.create_page(&draft) {
                    Ok(page) => {
                        let id = page.id.clone();
                        if self.workspace.add_page(page.clone()).is_ok() {
                            let _ = self.last_committed.add_page(page);
                            self.workspace.settings.landing_page = Some(id);
                        }
                    }
                    Err(error) => self.settings.status = Some(error.to_string()),
                }
            }
            Command::ExportWorkspace => {
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Choose export destination")
                    .pick_folder()
                {
                    self.settings.status =
                        Some(match write_workspace_export(&self.workspace, &folder) {
                            Ok(path) => {
                                format!("Workspace content exported to {}.", path.display())
                            }
                            Err(error) => format!("Workspace export failed: {error}"),
                        });
                }
            }
            Command::ExportMembers => match self.client.export_tree() {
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
                    let settings = &mut self.workspace.settings;
                    settings.sidebar_layout.initialize_shortcuts();
                }
                self.sidebar_customize = on;
                self.sidebar_menu = None;
            }
            Command::OpenSidebarMenu(menu) => self.sidebar_menu = Some(menu),
            Command::CloseSidebarMenu => self.sidebar_menu = None,
            Command::AddSidebarShortcut(page_id, label) => {
                self.workspace
                    .settings
                    .sidebar_layout
                    .add_shortcut(&page_id, &label);
            }
            Command::AddSidebarSection(title, source) => {
                self.workspace
                    .settings
                    .sidebar_layout
                    .add_section(&title, source);
            }
            Command::Sidebar(SidebarCmd::ToggleSectionHidden(id)) => {
                if let Some(section) = self.workspace.settings.sidebar_layout.section_mut(&id) {
                    section.hidden = !section.hidden;
                }
            }
            Command::Sidebar(SidebarCmd::ToggleShortcutHidden(section_id, shortcut_id)) => {
                if let Some(section) = self
                    .workspace
                    .settings
                    .sidebar_layout
                    .section_mut(&section_id)
                    && let Some(shortcut) = section
                        .shortcuts
                        .iter_mut()
                        .find(|shortcut| shortcut.id == shortcut_id)
                {
                    shortcut.hidden = !shortcut.hidden;
                }
            }
            Command::RemoveSidebarSection(id) => {
                self.workspace
                    .settings
                    .sidebar_layout
                    .sections
                    .retain(|section| section.id != id);
            }
            Command::RemoveSidebarShortcut(section_id, shortcut_id) => {
                if let Some(section) = self
                    .workspace
                    .settings
                    .sidebar_layout
                    .section_mut(&section_id)
                {
                    section
                        .shortcuts
                        .retain(|shortcut| shortcut.id != shortcut_id);
                }
            }
            Command::RenameSidebarSection(id, title) => {
                if let Some(section) = self.workspace.settings.sidebar_layout.section_mut(&id) {
                    section.title = title;
                }
            }
            Command::RenameSidebarShortcut(section_id, shortcut_id, title) => {
                if let Some(section) = self
                    .workspace
                    .settings
                    .sidebar_layout
                    .section_mut(&section_id)
                    && let Some(shortcut) = section
                        .shortcuts
                        .iter_mut()
                        .find(|shortcut| shortcut.id == shortcut_id)
                {
                    shortcut.label = title;
                }
            }
            Command::Sidebar(SidebarCmd::MoveToTab(section, shortcut, tab)) => {
                self.workspace.settings.sidebar_layout.move_to_tab(
                    &section,
                    shortcut.as_deref(),
                    tab.as_deref(),
                );
            }
            Command::Sidebar(SidebarCmd::SectionLimit(section, limit)) => {
                if let Some(section) = self.workspace.settings.sidebar_layout.section_mut(&section)
                {
                    section.entry_limit = limit;
                }
            }
            Command::Sidebar(SidebarCmd::ShortcutOpen(section, shortcut, mode)) => {
                if let Some(shortcut) = self
                    .workspace
                    .settings
                    .sidebar_layout
                    .section_mut(&section)
                    .and_then(|section| {
                        section
                            .shortcuts
                            .iter_mut()
                            .find(|item| item.id == shortcut)
                    })
                {
                    shortcut.open_in = mode;
                }
            }
            Command::Sidebar(SidebarCmd::ShortcutPanel(section, shortcut, panel)) => {
                if let Some(shortcut) = self
                    .workspace
                    .settings
                    .sidebar_layout
                    .section_mut(&section)
                    .and_then(|section| {
                        section
                            .shortcuts
                            .iter_mut()
                            .find(|item| item.id == shortcut)
                    })
                {
                    shortcut.settings_panel = panel;
                }
            }
            Command::Sidebar(SidebarCmd::MoveSection(id, index)) => {
                self.workspace
                    .settings
                    .sidebar_layout
                    .move_section(&id, index);
            }
            Command::Sidebar(SidebarCmd::MoveShortcut(from, shortcut_id, to, index)) => {
                self.workspace.settings.sidebar_layout.move_shortcut(
                    &from,
                    &shortcut_id,
                    &to,
                    index,
                );
            }
            Command::Sidebar(SidebarCmd::SetShowExcluded(_)) => {}
            Command::Sidebar(SidebarCmd::AddTab) => {
                self.workspace.settings.sidebar_layout.add_tab()
            }
            Command::Sidebar(SidebarCmd::SwitchTab(id)) => {
                self.workspace.settings.sidebar_layout.switch_tab(&id);
            }
            Command::Sidebar(SidebarCmd::RemoveTab(id)) => {
                self.workspace.settings.sidebar_layout.remove_tab(&id);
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
                self.workspace_dialog = Some(WorkspaceDialogMode::Create);
                self.workspace_name.clear();
                self.workspace_icon = "N".to_string();
                self.workspace_menu_open = false;
            }
            Command::OpenWorkspaceRename => {
                self.workspace_dialog = Some(WorkspaceDialogMode::Rename);
                self.workspace_name = self.workspace.name.clone();
                self.workspace_icon = self.workspace.settings.icon.clone();
                self.workspace_menu_open = false;
            }
            Command::CloseWorkspaceDialog => self.workspace_dialog = None,
            Command::SetWorkspaceName(name) => self.workspace_name = name,
            Command::SetWorkspaceIcon(icon) => self.workspace_icon = icon,
            Command::ConfirmWorkspaceDialog => {
                let name = self.workspace_name.trim().to_string();
                let icon = self.workspace_icon.clone();
                if !name.is_empty() {
                    match self.workspace_dialog {
                        Some(WorkspaceDialogMode::Create) => {
                            self.create_workspace(&name, &icon);
                        }
                        Some(WorkspaceDialogMode::Rename) => {
                            self.rename_workspace(&name, &icon);
                        }
                        None => {}
                    }
                }
                self.workspace_dialog = None;
            }
            Command::SwitchWorkspace(id) => {
                self.switch_workspace(&id);
                self.workspace_menu_open = false;
            }
            Command::DeleteWorkspace(id, confirmation) => {
                if !self.server.connected
                    && self.workspace.settings.id == id
                    && self.workspace.name == confirmation
                {
                    self.delete_workspace(&id);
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

    pub(super) fn set_device_preferences(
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
        if self.screenshot.is_none()
            && let Err(error) = device.save()
        {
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
            DictionaryAction::Close => self.settings.dictionary_draft = None,
            DictionaryAction::Edit(draft) => self.settings.dictionary_draft = Some(draft),
            DictionaryAction::Pick(file) => {
                if let Some(draft) = &mut self.settings.dictionary_draft
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Hunspell dictionary", &[file.extension()])
                        .pick_file()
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
