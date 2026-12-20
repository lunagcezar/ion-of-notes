//! Identities and durable outcomes for retryable cluster document mutations.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterMutationIdentity {
    pub id: String,
    pub member_id: String,
    pub fingerprint: String,
}

impl ClusterMutationIdentity {
    pub(crate) fn fingerprint(kind: &str, resource: &str, payload: &[u8]) -> String {
        let mut digest = Sha256::new();
        for part in [kind.as_bytes(), resource.as_bytes(), payload] {
            digest.update((part.len() as u64).to_be_bytes());
            digest.update(part);
        }
        format!("{:x}", digest.finalize())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterMutationOutcome {
    pub identity: ClusterMutationIdentity,
    pub workspace_revision: u64,
    pub collaboration_revision: u64,
}
