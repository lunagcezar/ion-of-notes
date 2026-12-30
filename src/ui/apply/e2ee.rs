//! Command family: desktop E2EE workspace setup, lock and unlock.

use crate::i18n;
use crate::model::WorkspaceContentMode;

use super::super::app::IonOfNotesApp;
use super::super::commands::Command;

use super::super::e2ee::{Completion, Directory, Effect, Operation};
use crate::app::DesktopApi;
use crate::client::Client;
use crate::e2ee::*;
use crate::model::DeviceRecord;

impl Operation {
    fn run(
        self,
        client: &mut Client<DesktopApi>,
        store: &dyn crate::credential_store::CredentialStore,
        workspace: &str,
        member: &str,
    ) -> Result<Effect, String> {
        Ok(match self {
            Self::Refresh => Effect::Directory(fetch_directory(client, store, workspace, member)?),
            Self::Enable => {
                Effect::Setup(initialize_e2ee_workspace(client, workspace, member, store)?)
            }
            Self::Recover(key) => Effect::Unlocked(
                unlock_e2ee_workspace(client, workspace, member, &key, store)?,
                false,
            ),
            Self::Device => Effect::Unlocked(
                unlock_e2ee_workspace_with_device(client, workspace, member, store)?,
                true,
            ),
            Self::Approve(request) => {
                approve_pairing(client, store, workspace, member, &request)?;
                Effect::Status("Needs verification")
            }
            Self::Start(id) => {
                start_device_verification(client, workspace, member, &id, store)?;
                Effect::Status("Verification started. Compare the code on both devices.")
            }
            Self::Ack(id) => {
                ack_e2ee_verification(client, workspace, member, &id, store)?;
                Effect::Status("Verification code confirmed. Waiting for the other device.")
            }
            Self::Impact(id) => Effect::RevocationImpact(
                client
                    .revocation_impact_e2ee_device_v2(&id)
                    .map_err(|error| error.to_string())?,
            ),
            Self::Revoke(id) => {
                let identity = load_active_device_identity(store, workspace, member)
                    .map_err(|error| error.to_string())?
                    .ok_or_else(|| i18n::ui_text("Shared pages require a trusted device"))?;
                let payload = crate::model::device_revocation_payload(
                    workspace,
                    member,
                    &id,
                    &identity.device_id,
                );
                let signature = identity.sign(&payload).map_err(|error| error.to_string())?;
                client
                    .revoke_e2ee_device_v2(
                        &id,
                        &crate::model::DeviceRevocationInput {
                            signed_by: identity.device_id,
                            signature,
                        },
                    )
                    .map_err(|error| error.to_string())?;
                Effect::Status("Device revoked.")
            }
            Self::Confirm(id) => {
                confirm_e2ee_verification(client, workspace, member, &id, store)?;
                Effect::Status("Device verified and trusted.")
            }
        })
    }
}

fn fetch_directory(
    client: &mut Client<DesktopApi>,
    store: &dyn crate::credential_store::CredentialStore,
    workspace_id: &str,
    member_id: &str,
) -> Result<Directory, String> {
    let devices = client.list_e2ee_devices_v2().map_err(|e| e.to_string())?;
    let challenges = client
        .list_e2ee_verifications_v2()
        .map_err(|e| e.to_string())?;
    reconcile_verification_codes(store, workspace_id, member_id, &challenges)
        .map_err(|e| e.to_string())?;
    let identity =
        load_active_device_identity(store, workspace_id, member_id).map_err(|e| e.to_string())?;
    let current = identity.as_ref().map(|d| d.device_id.clone());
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
                    workspace_id,
                    member_id,
                    &challenge,
                )
                .ok()
            })
        } else {
            crate::e2ee::load_verification_code(
                store,
                workspace_id,
                member_id,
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
    Ok(Directory { devices, prompts })
}

impl IonOfNotesApp {
    pub(in crate::ui) fn refresh_e2ee_devices(&mut self) {
        if self.workspace_is_encrypted() && self.e2ee.pending.is_none() {
            self.run_encryption(Operation::Refresh);
        }
    }

    fn run_encryption(&mut self, operation: Operation) {
        let refresh = matches!(operation, Operation::Refresh);
        if let Some(job) = &self.e2ee.pending
            && (!job.refresh || refresh)
        {
            return;
        }
        let workspace = self.workspace.settings.id.clone();
        let member = self.current_member_id();
        let store = self.e2ee_store.clone();
        if self.remote.is_remote() {
            let run = move |client: &mut Client<DesktopApi>| Completion {
                result: operation.run(client, store.as_ref(), &workspace, &member),
                workspace,
                member,
            };
            match self.session.client().api().spawn_remote_job(run) {
                Ok(Some(receiver)) => {
                    self.e2ee.pending = Some(super::super::e2ee::Pending { refresh, receiver })
                }
                Ok(None) => self.e2ee.error = Some("Remote session unavailable.".into()),
                Err(e) => self.e2ee.error = Some(e.to_string()),
            }
        } else {
            let result = operation.run(
                self.session.client_mut(),
                store.as_ref(),
                &workspace,
                &member,
            );
            self.finish_encryption(result);
        }
    }

    pub(in crate::ui) fn poll_encryption(&mut self) {
        let Some(job) = &self.e2ee.pending else {
            return;
        };
        use std::sync::mpsc::TryRecvError;
        let response = job.receiver.try_recv();
        if matches!(response, Err(TryRecvError::Empty)) {
            return;
        }
        self.e2ee.pending = None;
        match response {
            Ok(done)
                if done.workspace == self.workspace.settings.id
                    && done.member == self.current_member_id() =>
            {
                self.finish_encryption(done.result)
            }
            Ok(_) => (),
            Err(_) => self.e2ee.error = Some("Encryption worker stopped.".into()),
        }
    }

    fn finish_encryption(&mut self, result: Result<Effect, String>) {
        let effect = match result {
            Ok(effect) => effect,
            Err(error) => {
                self.e2ee.error = Some(error);
                self.e2ee.status = None;
                return;
            }
        };
        let status = match effect {
            Effect::Directory(directory) => {
                self.e2ee.verifications = std::sync::Arc::new(directory.prompts);
                self.install_devices(directory.devices);
                return;
            }
            Effect::Status(text) => text,
            Effect::RevocationImpact(impact) => {
                self.e2ee.revocation_impact = Some(impact);
                return;
            }
            Effect::Unlocked(unlocked, trusted) => {
                self.e2ee.content_key = Some(unlocked.content_key);
                self.e2ee.device_id = unlocked.device_id;
                self.e2ee.device_public_key = None;
                self.e2ee.unlock_input.clear();
                self.e2ee.recovery_unlock = false;
                if trusted {
                    "Workspace unlocked on this trusted device."
                } else {
                    "Workspace unlocked on this device."
                }
            }
            Effect::Setup(setup) => {
                self.e2ee.pending_setup = false;
                self.workspace.settings.content_mode = WorkspaceContentMode::E2ee;
                self.last_committed.settings.content_mode = WorkspaceContentMode::E2ee;
                self.e2ee.content_key = Some(setup.content_key);
                self.e2ee.recovery_key = Some(setup.recovery_key);
                self.e2ee.device_id = Some(setup.device_id);
                self.e2ee.device_public_key = Some(setup.device_public_key);
                "Workspace encryption enabled. Save the recovery key."
            }
        };
        self.e2ee.error = None;
        self.e2ee.status = Some(i18n::ui_text(status));
        self.refresh_e2ee_devices();
    }

    fn install_devices(&mut self, devices: Vec<DeviceRecord>) {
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
            let _ = crate::e2ee::lock_e2ee_workspace(self.e2ee_store.as_ref(), &workspace_id);
            self.e2ee.editor = Default::default();
            self.e2ee.shared_access = false;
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
    pub(super) fn apply_e2ee(&mut self, command: Command, ctx: &egui::Context) {
        match command {
            Command::SetPairingRequest(value) => self.e2ee.pairing_request = value,
            Command::CopyPairingRequest => {
                let store = self.e2ee_store.as_ref();
                let workspace = &self.workspace.settings.id;
                let member = self.current_member_id();
                match pairing_request(store, workspace, &member) {
                    Ok(request) => {
                        ctx.copy_text(request);
                        self.e2ee.device_id = load_active_device_id(store, workspace, &member)
                            .ok()
                            .flatten();
                        self.e2ee.status = Some(i18n::ui_text("Pairing request copied."));
                    }
                    Err(error) => self.e2ee.error = Some(error),
                }
            }
            Command::ApprovePairing => {
                if self.e2ee.device_trusted {
                    self.run_encryption(Operation::Approve(
                        self.e2ee.pairing_request.trim().to_owned(),
                    ));
                }
            }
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
                self.run_encryption(Operation::Recover(self.e2ee.unlock_input.clone()))
            }
            Command::UnlockE2eeWithDevice => self.run_encryption(Operation::Device),
            Command::LockE2ee => {
                if self.e2ee.editor.dirty() && self.e2ee.editor.has_conflict() {
                    self.e2ee.error = Some(i18n::ui_text(
                        "Resolve the encrypted page conflict before locking.",
                    ));
                    return;
                }
                if self.e2ee.editor.dirty()
                    && let Some(error) = self.e2ee.editor.save_blocker()
                {
                    self.e2ee.error = Some(error);
                    return;
                }
                if self.e2ee.editor.dirty() || self.e2ee.editor.pending_write() {
                    self.save_encrypted_editor(ctx, super::super::e2ee::editor::SaveIntent::Flush);
                    if self.e2ee.editor.dirty() || self.e2ee.editor.pending_write() {
                        self.e2ee.error = Some(i18n::ui_text(
                            "Finish saving the encrypted page before locking.",
                        ));
                        return;
                    }
                }
                let workspace_id = self.workspace.settings.id.clone();
                match crate::e2ee::lock_e2ee_workspace(self.e2ee_store.as_ref(), &workspace_id) {
                    Ok(()) => {
                        self.e2ee.editor = Default::default();
                        self.e2ee.shared_access = false;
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
                self.run_encryption(Operation::Enable);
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
            Command::StartE2eeVerification(id) => self.run_encryption(Operation::Start(id)),
            Command::AckE2eeVerification(id) => self.run_encryption(Operation::Ack(id)),
            Command::ConfirmE2eeVerification(id) => self.run_encryption(Operation::Confirm(id)),
            Command::SelectE2eeRevocation(target) => {
                self.e2ee.revoke_target = target.clone();
                self.e2ee.revocation_impact = None;
                if let Some(id) = target {
                    self.run_encryption(Operation::Impact(id));
                }
            }
            Command::ConfirmE2eeRevocation(id) => {
                if self.e2ee.device_trusted && self.e2ee.revoke_target.as_deref() == Some(&id) {
                    self.e2ee.revoke_target = None;
                    self.e2ee.revocation_impact = None;
                    self.run_encryption(Operation::Revoke(id));
                }
            }
            other => debug_assert!(false, "unexpected e2ee command: {other:?}"),
        }
    }
}
