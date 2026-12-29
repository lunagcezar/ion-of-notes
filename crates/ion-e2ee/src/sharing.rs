//! Signed MLS page sharing protocol contract (spec 0657).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use ion_model::Access;

use crate::{CryptoError, DeviceIdentity, DeviceRecord, EncryptedBlob, EncryptedE2eePage};

/// Per-page delivery state exposed by a sharing refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EncryptedPageState {
    Available,
    AwaitingEnrollment,
    AwaitingRotation,
    AccessRemoved,
    RecoveryRequired,
    Unavailable,
}

/// One shared page that could not be opened during refresh.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedPageIssue {
    pub page_id: String,
    pub state: EncryptedPageState,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlsPackage {
    pub device_id: String,
    pub reference: String,
    pub package: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MlsChange {
    Rotate {
        commit: String,
    },
    Add {
        device_id: String,
        package_reference: String,
        commit: String,
        welcome: String,
    },
    Remove {
        device_id: String,
        commit: String,
    },
}

impl MlsChange {
    pub fn commit(&self) -> &str {
        match self {
            Self::Add { commit, .. } | Self::Remove { commit, .. } | Self::Rotate { commit } => {
                commit
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MlsAction {
    PublishPackage {
        package: String,
    },
    Advance {
        page_id: String,
        expected_revision: u64,
        expected_epoch: Option<u64>,
        grants: BTreeMap<String, Access>,
        changes: Vec<MlsChange>,
        blob: EncryptedBlob,
    },
    Save {
        page_id: String,
        expected_revision: u64,
        epoch: u64,
        blob: EncryptedBlob,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlsRequest {
    pub id: uuid::Uuid,
    pub device_id: String,
    pub action: MlsAction,
    pub signature: String,
}

impl MlsRequest {
    pub fn sign(identity: &DeviceIdentity, action: MlsAction) -> Result<Self, CryptoError> {
        let mut request = Self {
            id: uuid::Uuid::new_v4(),
            device_id: identity.device_id.clone(),
            action,
            signature: String::new(),
        };
        request.signature =
            identity.sign(&request.payload(&identity.workspace_id, &identity.member_id)?)?;
        Ok(request)
    }

    pub fn verify(&self, device: &DeviceRecord) -> Result<(), CryptoError> {
        DeviceIdentity::verify_signature(
            &device.signing_key,
            &self.payload(&device.workspace_id, &device.member_id)?,
            &self.signature,
        )
    }

    fn payload(&self, workspace: &str, member: &str) -> Result<Vec<u8>, CryptoError> {
        serde_json::to_vec(&(
            "ion-of-notes:mls-mutation:v1",
            workspace,
            member,
            self.id,
            &self.device_id,
            &self.action,
        ))
        .map_err(|_| CryptoError::Serialization("MLS request".into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlsTransition {
    pub request_id: uuid::Uuid,
    pub signature: String,
    pub start_epoch: u64,
    pub changes: Vec<MlsChange>,
}

/// Confirmed result of one applied page save mutation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlsSaveReceipt {
    pub request_id: uuid::Uuid,
    pub signature: String,
    pub expected_revision: u64,
    pub epoch: u64,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlsGroupState {
    pub epoch: u64,
    pub grants: BTreeMap<String, Access>,
    pub devices: BTreeSet<String>,
    pub transitions: Vec<MlsTransition>,
    #[serde(default)]
    pub save_receipts: Vec<MlsSaveReceipt>,
    /// Epoch before which commit history was pruned; stale devices need readmission.
    #[serde(default)]
    pub history_floor: u64,
}

impl MlsGroupState {
    /// Keep the newest `max` transitions and raise the history floor for dropped commits.
    pub fn compact_transitions(&mut self, max: usize) {
        while self.transitions.len() > max {
            let dropped = self.transitions.remove(0);
            let end = dropped
                .start_epoch
                .saturating_add(dropped.changes.len() as u64);
            self.history_floor = self.history_floor.max(end);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlsSharedPage {
    pub page: EncryptedE2eePage,
    pub group: MlsGroupState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MlsMutationResult {
    pub page: Option<MlsSharedPage>,
}
