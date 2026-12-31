//! Retryable server mutation identities and durable outcomes (spec 0692).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterMutationIdentity {
    pub id: String,
    pub member_id: String,
    pub fingerprint: String,
}

impl ClusterMutationIdentity {
    /// Deterministic fingerprint of one method/path/payload mutation.
    pub fn fingerprint(kind: &str, resource: &str, payload: &[u8]) -> String {
        let mut digest = Sha256::new();
        for part in [kind.as_bytes(), resource.as_bytes(), payload] {
            digest.update((part.len() as u64).to_be_bytes());
            digest.update(part);
        }
        format!("{:x}", digest.finalize())
    }
}

/// Unambiguous identity of the resource created or changed by a committed
/// mutation, used for explicit recovery when the original response is lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommittedMutationResource {
    pub resource_kind: String,
    pub resource_id: String,
    #[serde(default)]
    pub committed_revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterMutationOutcome {
    pub identity: ClusterMutationIdentity,
    pub workspace_revision: u64,
    pub collaboration_revision: u64,
    /// Acceptance time of an HTTP mutation. Zero identifies older outcomes.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub created_at: u64,
    /// Original response, when the handler can prepare it before commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<ion_contract::ApiResponse>,
    /// Resource identity recorded with the committed outcome (spec 0734).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<CommittedMutationResource>,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}
