//! Pending durable mutation outcomes attached to persistence writes.

use crate::cluster::{ClusterMutationIdentity, ClusterMutationOutcome, CommittedMutationResource};

/// One keyed request while the handler prepares its durable effect.
pub struct PendingMutation {
    pub(super) identity: ClusterMutationIdentity,
    pub(super) created_at: u64,
    pub(super) response: Option<crate::server::ApiResponse>,
    pub(super) resource: Option<CommittedMutationResource>,
}

impl PendingMutation {
    pub(super) fn new(identity: ClusterMutationIdentity, created_at: u64) -> Self {
        Self {
            identity,
            created_at,
            response: None,
            resource: None,
        }
    }
}

impl PendingMutation {
    pub(super) fn outcome(
        &self,
        workspace_revision: u64,
        collaboration_revision: u64,
    ) -> ClusterMutationOutcome {
        ClusterMutationOutcome {
            identity: self.identity.clone(),
            workspace_revision,
            collaboration_revision,
            created_at: self.created_at,
            response: self.response.clone(),
            resource: self.resource.clone().map(|mut resource| {
                resource.committed_revision = workspace_revision;
                resource
            }),
        }
    }
}
