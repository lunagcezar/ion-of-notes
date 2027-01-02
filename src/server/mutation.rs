//! Shared page-mutation admission and server-owned revision normalization
//! (R33-01/R33-02/R33-04, specs 0843).
//!
//! Every page command builds a candidate page, normalizes its server-owned
//! edit revision from the persisted baseline/tombstone, and validates the
//! candidate against shared workspace integrity before persistence, response
//! preparation or durable outcome construction.

use crate::model::{Page, Workspace, WorkspaceIntegrity};

pub(super) struct PreparedPageMutation {
    pub page: Page,
}

/// Revision policy for an existing page whose candidate content is known.
pub(super) fn normalized_revision(previous: &Page, candidate: &Page) -> (u64, bool) {
    if previous.same_content_ignoring_revision(candidate) {
        (previous.edit_revision, false)
    } else {
        (previous.edit_revision.saturating_add(1), true)
    }
}

/// Admit one page candidate against the current workspace and normalize its
/// server-owned revision from either the persisted page or deleted-id policy.
pub(super) fn prepare_page_mutation(
    workspace: &Workspace,
    previous: Option<&Page>,
    mut candidate: Page,
    initial_revision: u64,
) -> Result<PreparedPageMutation, String> {
    let revision = match previous {
        Some(previous) => normalized_revision(previous, &candidate).0,
        None => initial_revision,
    };
    candidate.edit_revision = revision;
    WorkspaceIntegrity::validate_page_candidate(workspace, &candidate)
        .map_err(|error| error.to_string())?;
    Ok(PreparedPageMutation { page: candidate })
}
