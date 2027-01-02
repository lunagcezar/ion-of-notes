//! Whole-workspace read and replace use cases.

use crate::collab::ChangeOp;
use crate::model::{Page, Workspace};

use super::super::WorkspaceServer;
use super::UseCaseError;

fn validate_editor_snapshot(current: &Workspace, next: &Workspace) -> Result<(), String> {
    let encrypted = crate::model::WorkspaceContentMode::E2ee;
    if current.settings.id == next.settings.id
        && current.settings.content_mode != next.settings.content_mode
    {
        return Err("Change encryption through workspace encryption settings.".into());
    }
    if next.settings.content_mode == encrypted
        && (!next.pages.is_empty()
            || !next.comments.is_empty()
            || !next.file_uploads.is_empty()
            || !next.databases.is_empty()
            || !next.assets.is_empty())
    {
        return Err("Encrypted workspaces cannot store conventional content.".into());
    }
    Ok(())
}

/// Reject a replacement snapshot built from an outdated base of the same
/// workspace. Switching to a different workspace id remains an explicit
/// catalog transition rather than an ordinary snapshot replacement.
fn validate_source_revision(current: &Workspace, next: &Workspace) -> Result<(), String> {
    if current.settings.id == next.settings.id {
        if next.version != current.version {
            return Err(format!(
                "stale workspace snapshot: expected revision {} but server is at {}",
                next.version, current.version
            ));
        }
        if next.revision_digest != current.revision_digest {
            return Err(format!(
                "stale workspace snapshot: content digest does not match revision {}",
                current.version
            ));
        }
    }
    Ok(())
}

/// Replace the workspace, record changed pages, persist and return the result.
pub(in crate::server) fn replace_workspace(
    server: &mut WorkspaceServer,
    mut workspace: Workspace,
) -> Result<Workspace, UseCaseError> {
    validate_source_revision(&server.workspace, &workspace).map_err(UseCaseError::Invalid)?;
    if server.has_cluster() {
        workspace
            .settings
            .id
            .clone_from(&server.workspace.settings.id);
        workspace.version = server.workspace.version;
    }
    validate_editor_snapshot(&server.workspace, &workspace).map_err(UseCaseError::Invalid)?;
    crate::model::WorkspaceIntegrity::validate(&workspace)
        .map_err(|error| UseCaseError::Invalid(error.to_string()))?;
    let collab_before = server.collab.clone();
    let before = install_workspace(server, workspace);
    if let Err(error) = server.write(ChangeOp::Replace, "__workspace__") {
        server.workspace = before;
        server.collab = collab_before;
        server.publish_snapshot();
        return Err(UseCaseError::Storage(error.to_string()));
    }
    Ok(server.workspace.clone())
}

/// Explicit desktop snapshot submission with a source revision (spec 0751).
#[derive(Debug, Clone)]
pub struct WorkspaceSnapshotSubmission {
    pub workspace_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub workspace: Workspace,
}

#[cfg(any(feature = "desktop", feature = "android"))]
impl WorkspaceServer {
    pub(crate) fn submit_workspace_snapshot(
        &mut self,
        workspace: Workspace,
    ) -> std::io::Result<Workspace> {
        let submission = WorkspaceSnapshotSubmission {
            workspace_id: workspace.settings.id.clone(),
            expected_revision: workspace.version,
            operation_id: uuid::Uuid::new_v4().to_string(),
            workspace,
        };
        self.submit_workspace_snapshot_submission(submission)
    }

    pub(crate) fn submit_workspace_snapshot_submission(
        &mut self,
        submission: WorkspaceSnapshotSubmission,
    ) -> std::io::Result<Workspace> {
        use crate::cluster::ClusterMutationIdentity;

        self.prepare_snapshot_mutation()?;
        let operation_id = submission.operation_id.trim();
        if operation_id.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "workspace snapshot requires an operation id",
            ));
        }
        if submission.workspace_id != self.workspace.settings.id
            || submission.workspace.settings.id != self.workspace.settings.id
            || submission.workspace_id != submission.workspace.settings.id
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "workspace snapshot belongs to a different workspace",
            ));
        }
        if submission.workspace.version != submission.expected_revision {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "workspace snapshot revision mismatch: expected {} but snapshot was built from {}",
                    submission.expected_revision, submission.workspace.version
                ),
            ));
        }
        let payload = serde_json::to_vec(&(
            &submission.workspace_id,
            submission.expected_revision,
            &submission.workspace.revision_digest,
            &submission.workspace,
        ))
        .map_err(std::io::Error::other)?;
        let identity = ClusterMutationIdentity {
            id: operation_id.to_string(),
            member_id: "__workspace_snapshot__".to_string(),
            fingerprint: ClusterMutationIdentity::fingerprint(
                "workspace-snapshot",
                &submission.workspace_id,
                &payload,
            ),
        };
        let stored = self
            .load_committed_mutation(&identity, "workspace-snapshot")
            .map_err(|response| std::io::Error::other(response.body))?;
        if let Some(stored) = stored {
            if stored.identity.fingerprint != identity.fingerprint {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "workspace snapshot operation id was reused with different content",
                ));
            }
            return Ok(self.workspace.clone());
        }
        if submission.expected_revision != self.workspace.version {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "stale workspace snapshot: expected revision {} but server is at {}",
                    submission.expected_revision, self.workspace.version
                ),
            ));
        }
        if submission.workspace.revision_digest != self.workspace.revision_digest {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "stale workspace snapshot: content digest does not match revision {}",
                    self.workspace.version
                ),
            ));
        }
        let mut workspace = submission.workspace;
        validate_editor_snapshot(&self.workspace, &workspace).map_err(std::io::Error::other)?;
        crate::model::WorkspaceIntegrity::validate(&workspace).map_err(|error| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, error.to_string())
        })?;
        workspace.version = self.workspace.version;
        let baseline_workspace_version = self.workspace.version;
        let baseline_collab_version = self.collab.version;
        let created_at = crate::server::unix_seconds();
        let (result, _) =
            self.with_cluster_mutation(Some(identity.clone()), created_at, |server| {
                let collab_before = server.collab.clone();
                let before = install_workspace(server, workspace);
                if let Err(error) = server.commit_with_persistence(
                    ChangeOp::Replace,
                    "__workspace__",
                    Self::try_queue_snapshot,
                    crate::cluster::ClusterWriteScope::Full,
                    false,
                ) {
                    server.workspace = before;
                    server.collab = collab_before;
                    return Err(error);
                }
                Ok(())
            });
        result?;
        self.begin_pending_recovery(
            &identity,
            baseline_workspace_version,
            baseline_collab_version,
            Vec::new(),
        );
        if self.persistence.snapshot_store.is_none() && !self.has_cluster() {
            self.remember_memory_snapshot_outcome(&identity, created_at);
        }
        Ok(self.workspace.clone())
    }
}

fn install_workspace(server: &mut WorkspaceServer, workspace: Workspace) -> Workspace {
    server
        .collab
        .switch_encryption(&server.workspace.settings.id, &workspace.settings.id);
    let actor = server.collab.owner_id();
    for page in &workspace.pages {
        let changed = server
            .workspace
            .page(&page.id)
            .is_none_or(|old| old != page);
        if changed {
            server.collab.record_version(page, &actor);
        }
    }
    std::mem::replace(&mut server.workspace, workspace)
}

/// Append a parent-first batch and persist it together with its version records.
pub(in crate::server) fn import_pages(
    server: &mut WorkspaceServer,
    pages: Vec<Page>,
) -> Result<Vec<Page>, UseCaseError> {
    if pages.is_empty() || pages.len() > 500 {
        return Err(UseCaseError::Invalid(
            "Select between 1 and 500 pages.".to_string(),
        ));
    }
    let actor = server.current_actor();
    let mut candidate = server.workspace.clone();
    let mut imported_ids = std::collections::HashSet::new();
    let mut order = Vec::with_capacity(pages.len());
    for mut page in pages {
        if page.id.trim().is_empty() || page.title.trim().is_empty() {
            return Err(UseCaseError::Invalid(
                "Imported pages require an ID and a title.".to_string(),
            ));
        }
        if let Some(parent) = &page.parent {
            if !imported_ids.contains(parent) {
                return Err(UseCaseError::Invalid(
                    "An imported page must follow its imported parent.".to_string(),
                ));
            }
            if let Some(parent_page) = candidate.page_mut(parent) {
                parent_page.append_subpage(&page.id);
            }
        }
        page.created_by = actor.clone();
        page.edit_revision = server.collab.initial_page_edit_revision(&page.id);
        let id = page.id.clone();
        candidate
            .add_page(page)
            .map_err(|error| UseCaseError::Invalid(error.to_string()))?;
        imported_ids.insert(id.clone());
        order.push(id);
    }
    crate::model::WorkspaceIntegrity::validate(&candidate)
        .map_err(|error| UseCaseError::Invalid(error.to_string()))?;
    let added: Vec<_> = order
        .iter()
        .filter_map(|id| candidate.page(id).cloned())
        .collect();
    let before = std::mem::replace(&mut server.workspace, candidate);
    let collab_before = server.collab.clone();
    for page in &added {
        server.collab.record_version(page, &actor);
    }
    if let Err(error) = server.write(ChangeOp::Replace, "*") {
        server.workspace = before;
        server.collab = collab_before;
        server.publish_snapshot();
        return Err(UseCaseError::Storage(error.to_string()));
    }
    for page in &added {
        server.notify(super::super::events::DomainEvent::PageCreated {
            page_id: page.id.clone(),
            parent: page.parent.clone(),
        });
    }
    Ok(added)
}
