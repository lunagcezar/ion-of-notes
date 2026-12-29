//! Members, shares, sync, export and realtime-contract use cases.

use crate::collab::{
    ExportFile, Member, MemberDraft, RealtimeContract, Share, export_tree,
    realtime_contract as realtime_contract_value,
};

use super::super::WorkspaceServer;
use super::UseCaseError;

/// The people directory.
pub(in crate::server) fn list_members(server: &WorkspaceServer) -> Vec<Member> {
    server.collab.members.clone()
}

/// Invite one member and persist the collaboration document.
pub(in crate::server) fn invite_member(
    server: &mut WorkspaceServer,
    draft: MemberDraft,
) -> Result<Member, UseCaseError> {
    if draft.name.trim().is_empty() || draft.email.trim().is_empty() {
        return Err(UseCaseError::Invalid(
            "member name and email must not be empty".to_string(),
        ));
    }
    let mut collab = server.collab.clone();
    let member = collab.invite(draft);
    let event = server.access_changed_event("workspace member invited");
    server
        .commit_collab_candidate(collab, event)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    Ok(member)
}

/// Issue a one-time registration token for an existing member (spec-155).
pub(in crate::server) fn issue_invite(
    server: &mut WorkspaceServer,
    member_id: &str,
) -> Result<(String, String), UseCaseError> {
    let mut collab = server.collab.clone();
    let Some((token, expires_at)) = collab.create_invite(member_id) else {
        return Err(UseCaseError::NotFound("member not found".to_string()));
    };
    let event = server.access_changed_event("workspace invitation issued");
    server
        .commit_collab_candidate(collab, event)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    Ok((token, expires_at))
}

/// Permission grants, optionally filtered by page.
pub(in crate::server) fn list_shares(server: &WorkspaceServer, page: Option<&str>) -> Vec<Share> {
    match page {
        Some(page) if !page.is_empty() => server.collab.shares_for(page),
        _ => server.collab.shares.clone(),
    }
}

/// Set one permission grant and persist it.
pub(in crate::server) fn set_share(
    server: &mut WorkspaceServer,
    share: Share,
) -> Result<Share, UseCaseError> {
    if server.collab.mls_pages.contains_key(&share.page_id) {
        return Err(UseCaseError::Invalid(
            "MLS page permissions require a signed group transaction".into(),
        ));
    }
    let mut collab = server.collab.clone();
    collab.set_access(share.clone());
    let event = server.access_changed_event("page share changed");
    server
        .commit_collab_candidate(collab, event)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    Ok(share)
}

/// The Notion-style export tree.
pub(in crate::server) fn export(server: &WorkspaceServer) -> Vec<ExportFile> {
    export_tree(&server.workspace, &server.collab.members)
}

/// The decided realtime/CRDT contract as data.
pub(in crate::server) fn realtime_contract() -> RealtimeContract {
    realtime_contract_value()
}
