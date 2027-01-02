//! Desktop E2EE workspace lock and recovery state (specs 605-611 UI wiring).

pub(super) mod editor;

use std::sync::Arc;

use crate::credential_store::CredentialStore;
use crate::e2ee::{load_active_device_id, load_device_identity, load_workspace_key};
use crate::model::{DeviceRecord, DeviceRevocationImpact, Workspace, WorkspaceContentMode};

use super::view::E2eeVerificationView;

/// Session state for the active workspace's client-side encryption keys.
pub(super) struct E2eeState {
    pub(super) pending: Option<Pending>,
    pub(super) editor: editor::Editor,
    pub(super) content_key: Option<String>,
    /// Cached device-local draft recovery key for MLS recipients (spec 0847/0850).
    pub(super) local_draft_key: Option<String>,
    pub(super) shared_access: bool,
    pub(super) shared_member: Option<String>,
    pub(super) revoke_target: Option<String>,
    pub(super) revocation_impact: Option<DeviceRevocationImpact>,
    pub(super) recovery_key: Option<String>,
    pub(super) device_id: Option<String>,
    pub(super) device_public_key: Option<String>,
    pub(super) unlock_input: String,
    pub(super) next_refresh: f64,
    pub(super) pairing_request: String,
    pub(super) pending_setup: bool,
    pub(super) recovery_unlock: bool,
    pub(super) status: Option<String>,
    pub(super) error: Option<String>,
    pub(super) devices: Arc<Vec<DeviceRecord>>,
    pub(super) device_trusted: bool,
    pub(super) verifications: Arc<Vec<E2eeVerificationView>>,
}

impl Default for E2eeState {
    fn default() -> Self {
        Self {
            content_key: None,
            local_draft_key: None,
            shared_access: false,
            shared_member: None,
            revoke_target: None,
            revocation_impact: None,
            recovery_key: None,
            device_id: None,
            device_public_key: None,
            unlock_input: String::new(),
            next_refresh: 0.,
            pending: None,
            editor: editor::Editor::default(),
            pairing_request: String::new(),
            pending_setup: false,
            recovery_unlock: false,
            status: None,
            error: None,
            devices: Arc::new(Vec::new()),
            device_trusted: false,
            verifications: Arc::new(Vec::new()),
        }
    }
}

impl E2eeState {
    pub(super) fn unlocked(&self) -> bool {
        self.content_key.is_some()
    }

    /// Rebind lock/device state when switching or reloading a workspace.
    pub(super) fn reset_for_workspace(
        &mut self,
        workspace: &Workspace,
        member_id: &str,
        store: &dyn CredentialStore,
    ) {
        let workspace_id = workspace.settings.id.clone();
        *self = Self::default();
        if workspace.settings.content_mode != WorkspaceContentMode::E2ee {
            return;
        }
        self.pending_setup = crate::e2ee::setup_pending(store, &workspace_id, member_id);
        self.content_key = load_workspace_key(store, &workspace_id).ok().flatten();
        self.device_id = load_active_device_id(store, &workspace_id, member_id)
            .ok()
            .flatten()
            .filter(|device_id| {
                load_device_identity(store, &workspace_id, member_id, device_id)
                    .ok()
                    .flatten()
                    .is_some()
            });
    }
}

pub(super) enum Operation {
    Refresh,
    Enable,
    Recover(String),
    Device,
    Approve(String),
    Start(String),
    Ack(String),
    Confirm(String),
    Impact(String),
    Revoke(String),
}
pub(super) struct Directory {
    pub devices: Vec<DeviceRecord>,
    pub prompts: Vec<E2eeVerificationView>,
}
pub(super) enum Effect {
    Directory(Directory),
    Setup(crate::e2ee::E2eeWorkspaceSetup),
    Unlocked(crate::e2ee::E2eeUnlockedWorkspace, bool),
    Status(&'static str),
    RevocationImpact(DeviceRevocationImpact),
}
pub(super) struct Completion {
    pub workspace: String,
    pub member: String,
    pub result: Result<Effect, String>,
}
pub(super) struct Pending {
    pub refresh: bool,
    pub receiver: std::sync::mpsc::Receiver<Completion>,
}
