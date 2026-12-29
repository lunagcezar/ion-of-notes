//! Command family: desktop E2EE workspace setup, lock and unlock.

use crate::i18n;
use crate::model::WorkspaceContentMode;

use super::super::app::IonOfNotesApp;
use super::super::commands::Command;

impl IonOfNotesApp {
    pub(in crate::ui) fn refresh_e2ee_devices(&mut self) {
        if self.workspace.settings.content_mode != WorkspaceContentMode::E2ee {
            self.e2ee.devices = Default::default();
            return;
        }
        match self.session.client_mut().list_e2ee_devices_v2() {
            Ok(devices) => self.e2ee.devices = std::sync::Arc::new(devices),
            Err(error) => {
                if self.e2ee.error.is_none() {
                    self.e2ee.error = Some(error.to_string());
                }
            }
        }
    }

    pub(super) fn apply_e2ee(&mut self, command: Command, ctx: &egui::Context) {
        match command {
            Command::SetWorkspaceCreateE2ee(enabled) => {
                self.workspace_create_e2ee = enabled;
            }
            Command::OpenE2eeWorkspaceCreate => {
                self.close_overlays();
                self.workspace_dialog = Some(super::super::commands::WorkspaceDialogMode::Create);
                self.workspace_create_e2ee = true;
                self.workspace_name.clear();
                self.workspace_icon.clear();
                self.workspace_icon_asset = None;
                self.page_status = None;
            }
            Command::OpenE2eeSettings => {
                self.close_overlays();
                self.settings.open = true;
                self.settings.page = "Encryption".to_string();
                self.settings.query.clear();
                self.settings.status = None;
                self.e2ee.error = None;
                self.refresh_e2ee_devices();
            }
            Command::SetE2eeUnlockInput(value) => {
                self.e2ee.unlock_input = value;
                self.e2ee.error = None;
            }
            Command::UseE2eeRecoveryKey => {
                self.e2ee.recovery_unlock = true;
                self.e2ee.error = None;
            }
            Command::UnlockE2ee => {
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = self.current_member_id();
                let recovery_key = self.e2ee.unlock_input.clone();
                let store = std::sync::Arc::clone(&self.e2ee_store);
                let result = crate::e2ee::unlock_e2ee_workspace(
                    self.session.client_mut(),
                    &workspace_id,
                    &member_id,
                    &recovery_key,
                    store.as_ref(),
                );
                match result {
                    Ok(unlocked) => {
                        self.e2ee.content_key = Some(unlocked.content_key);
                        self.e2ee.device_id = unlocked.device_id;
                        self.e2ee.device_public_key = None;
                        self.e2ee.unlock_input.clear();
                        self.e2ee.recovery_unlock = false;
                        self.e2ee.error = None;
                        self.e2ee.status =
                            Some(i18n::ui_text("Workspace unlocked on this device."));
                        self.refresh_e2ee_devices();
                    }
                    Err(error) => {
                        self.e2ee.error = Some(error);
                        self.e2ee.status = None;
                    }
                }
            }
            Command::UnlockE2eeWithDevice => {
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = self.current_member_id();
                let store = std::sync::Arc::clone(&self.e2ee_store);
                let result = crate::e2ee::unlock_e2ee_workspace_with_device(
                    self.session.client_mut(),
                    &workspace_id,
                    &member_id,
                    store.as_ref(),
                );
                match result {
                    Ok(unlocked) => {
                        self.e2ee.content_key = Some(unlocked.content_key);
                        self.e2ee.device_id = unlocked.device_id;
                        self.e2ee.device_public_key = None;
                        self.e2ee.unlock_input.clear();
                        self.e2ee.recovery_unlock = false;
                        self.e2ee.error = None;
                        self.e2ee.status =
                            Some(i18n::ui_text("Workspace unlocked on this trusted device."));
                        self.refresh_e2ee_devices();
                    }
                    Err(error) => {
                        self.e2ee.error = Some(error);
                        self.e2ee.status = None;
                    }
                }
            }
            Command::LockE2ee => {
                let workspace_id = self.workspace.settings.id.clone();
                match crate::e2ee::lock_e2ee_workspace(self.e2ee_store.as_ref(), &workspace_id) {
                    Ok(()) => {
                        self.e2ee.content_key = None;
                        self.e2ee.recovery_key = None;
                        self.e2ee.device_public_key = None;
                        self.e2ee.unlock_input.clear();
                        self.e2ee.recovery_unlock = false;
                        self.e2ee.error = None;
                        self.e2ee.status = Some(i18n::ui_text("Workspace locked."));
                    }
                    Err(error) => {
                        self.e2ee.error = Some(error.to_string());
                    }
                }
            }
            Command::EnableE2eeWorkspace => {
                if self.workspace.settings.content_mode == WorkspaceContentMode::E2ee {
                    return;
                }
                if !self.workspace.pages.is_empty()
                    || !self.workspace.comments.is_empty()
                    || !self.workspace.file_uploads.is_empty()
                    || !self.workspace.databases.is_empty()
                    || !self.workspace.assets.is_empty()
                {
                    self.e2ee.error = Some(i18n::ui_text(
                        "Only an empty workspace can be enabled for end-to-end encryption.",
                    ));
                    return;
                }
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = self.current_member_id();
                let store = std::sync::Arc::clone(&self.e2ee_store);
                let result = crate::e2ee::initialize_e2ee_workspace(
                    self.session.client_mut(),
                    &workspace_id,
                    &member_id,
                    store.as_ref(),
                );
                match result {
                    Ok(setup) => {
                        self.workspace.settings.content_mode = WorkspaceContentMode::E2ee;
                        self.last_committed.settings.content_mode = WorkspaceContentMode::E2ee;
                        self.e2ee.content_key = Some(setup.content_key);
                        self.e2ee.recovery_key = Some(setup.recovery_key);
                        self.e2ee.device_id = Some(setup.device_id);
                        self.e2ee.device_public_key = Some(setup.device_public_key);
                        self.e2ee.status = Some(i18n::ui_text(
                            "Workspace encryption enabled. Save the recovery key.",
                        ));
                        self.e2ee.error = None;
                        self.refresh_e2ee_devices();
                    }
                    Err(error) => {
                        self.e2ee.error = Some(error);
                    }
                }
            }
            Command::DismissE2eeRecoveryKey => {
                self.e2ee.recovery_key = None;
                self.e2ee.status = Some(i18n::ui_text("Recovery key hidden."));
            }
            Command::CopyE2eeRecoveryKey => {
                if let Some(key) = self.e2ee.recovery_key.clone() {
                    ctx.copy_text(key);
                    self.e2ee.status = Some(i18n::ui_text("Recovery key copied."));
                }
            }
            Command::RefreshE2eeDevices => {
                self.e2ee.error = None;
                self.refresh_e2ee_devices();
            }
            other => debug_assert!(false, "unexpected e2ee command: {other:?}"),
        }
    }
}
