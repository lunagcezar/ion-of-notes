//! Command family: desktop E2EE workspace setup, lock and unlock.

use crate::i18n;
use crate::model::WorkspaceContentMode;

use super::super::app::IonOfNotesApp;
use super::super::commands::Command;

impl IonOfNotesApp {
    pub(in crate::ui) fn refresh_e2ee_devices(&mut self) {
        if self.workspace.settings.content_mode != WorkspaceContentMode::E2ee {
            self.e2ee.devices = Default::default();
            self.e2ee.device_trusted = false;
            return;
        }
        match self.session.client_mut().list_e2ee_devices_v2() {
            Ok(devices) => {
                let active = self.e2ee.device_id.clone();
                self.e2ee.device_trusted = active.as_deref().is_some_and(|device_id| {
                    devices
                        .iter()
                        .any(|device| device.device_id == device_id && device.is_trusted())
                });
                if active.as_deref().is_some_and(|device_id| {
                    devices
                        .iter()
                        .any(|device| device.device_id == device_id && device.revoked_at.is_some())
                }) {
                    let workspace_id = self.workspace.settings.id.clone();
                    let _ =
                        crate::e2ee::lock_e2ee_workspace(self.e2ee_store.as_ref(), &workspace_id);
                    self.e2ee.content_key = None;
                    self.e2ee.recovery_key = None;
                    self.e2ee.device_public_key = None;
                    self.e2ee.recovery_unlock = true;
                    self.e2ee.error = Some(i18n::ui_text(
                        "This device was revoked. Unlock with the recovery key.",
                    ));
                }
                self.e2ee.devices = std::sync::Arc::new(devices);
            }
            Err(error) => {
                if self.e2ee.error.is_none() {
                    self.e2ee.error = Some(error.to_string());
                }
            }
        }
    }

    pub(in crate::ui) fn refresh_e2ee_verifications(&mut self) {
        if self.workspace.settings.content_mode != WorkspaceContentMode::E2ee {
            self.e2ee.verifications = Default::default();
            return;
        }
        let workspace_id = self.workspace.settings.id.clone();
        let member_id = self.current_member_id();
        let Ok(challenges) = self.session.client_mut().list_e2ee_verifications_v2() else {
            return;
        };
        if let Err(error) = crate::e2ee::reconcile_verification_codes(
            self.e2ee_store.as_ref(),
            &workspace_id,
            &member_id,
            &challenges,
        ) {
            self.e2ee.error = Some(error.to_string());
            self.e2ee.verifications = Default::default();
            return;
        }
        let identity = crate::e2ee::load_active_device_identity(
            self.e2ee_store.as_ref(),
            &workspace_id,
            &member_id,
        )
        .ok()
        .flatten();
        let current = self.e2ee.device_id.clone();
        let mut prompts = Vec::new();
        for challenge in challenges {
            let is_initiator = current.as_deref() == Some(challenge.initiator_device_id.as_str());
            let is_target = current.as_deref() == Some(challenge.target_device_id.as_str());
            if !is_initiator && !is_target {
                continue;
            }
            let code = if is_target {
                identity.as_ref().and_then(|identity| {
                    crate::model::open_device_verification_code(
                        identity,
                        &workspace_id,
                        &member_id,
                        &challenge,
                    )
                    .ok()
                })
            } else {
                crate::e2ee::load_verification_code(
                    self.e2ee_store.as_ref(),
                    &workspace_id,
                    &member_id,
                    &challenge.challenge_id,
                )
                .ok()
                .flatten()
            };
            prompts.push(super::super::view::E2eeVerificationView {
                challenge_id: challenge.challenge_id,
                code,
                target_confirmed: challenge.target_confirmed_at.is_some(),
                current_is_initiator: is_initiator,
                current_is_target: is_target,
            });
        }
        self.e2ee.verifications = std::sync::Arc::new(prompts);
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
                self.refresh_e2ee_verifications();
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
                if self.workspace.settings.content_mode == WorkspaceContentMode::E2ee
                    && !self.e2ee.pending_setup
                {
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
                        self.e2ee.pending_setup = false;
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
                self.refresh_e2ee_verifications();
            }
            Command::StartE2eeVerification(target_device_id) => {
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = self.current_member_id();
                let store = std::sync::Arc::clone(&self.e2ee_store);
                let result = crate::e2ee::start_device_verification(
                    self.session.client_mut(),
                    &workspace_id,
                    &member_id,
                    &target_device_id,
                    store.as_ref(),
                );
                match result {
                    Ok((_challenge, _code)) => {
                        self.e2ee.error = None;
                        self.e2ee.status = Some(i18n::ui_text(
                            "Verification started. Compare the code on both devices.",
                        ));
                        self.refresh_e2ee_devices();
                        self.refresh_e2ee_verifications();
                    }
                    Err(error) => {
                        self.e2ee.error = Some(error);
                        self.e2ee.status = None;
                    }
                }
            }
            Command::AckE2eeVerification(challenge_id) => {
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = self.current_member_id();
                let store = std::sync::Arc::clone(&self.e2ee_store);
                let result = crate::e2ee::ack_e2ee_verification(
                    self.session.client_mut(),
                    &workspace_id,
                    &member_id,
                    &challenge_id,
                    store.as_ref(),
                );
                match result {
                    Ok(_) => {
                        self.e2ee.error = None;
                        self.e2ee.status = Some(i18n::ui_text(
                            "Verification code confirmed. Waiting for the other device.",
                        ));
                        self.refresh_e2ee_devices();
                        self.refresh_e2ee_verifications();
                    }
                    Err(error) => {
                        self.e2ee.error = Some(error);
                        self.e2ee.status = None;
                    }
                }
            }
            Command::ConfirmE2eeVerification(challenge_id) => {
                let workspace_id = self.workspace.settings.id.clone();
                let member_id = self.current_member_id();
                let store = std::sync::Arc::clone(&self.e2ee_store);
                let result = crate::e2ee::confirm_e2ee_verification(
                    self.session.client_mut(),
                    &workspace_id,
                    &member_id,
                    &challenge_id,
                    store.as_ref(),
                );
                match result {
                    Ok(_) => {
                        self.e2ee.error = None;
                        self.e2ee.status = Some(i18n::ui_text("Device verified and trusted."));
                        self.refresh_e2ee_devices();
                        self.refresh_e2ee_verifications();
                    }
                    Err(error) => {
                        self.e2ee.error = Some(error);
                        self.e2ee.status = None;
                    }
                }
            }
            other => debug_assert!(false, "unexpected e2ee command: {other:?}"),
        }
    }
}
