//! Whole-workspace read and replace use cases.

use crate::collab::ChangeOp;
use crate::model::{Page, Workspace};

use super::super::WorkspaceServer;
use super::UseCaseError;

/// Replace the workspace, record changed pages, persist and return the result.
pub(in crate::server) fn replace_workspace(
    server: &mut WorkspaceServer,
    workspace: Workspace,
) -> Result<Workspace, UseCaseError> {
    let actor = server.collab.owner_id();
    for page in &workspace.pages {
        let changed = server
            .workspace
            .page(&page.id)
            .map(|old| old != page)
            .unwrap_or(true);
        if changed {
            server.collab.record_version(page, &actor);
        }
    }
    server.workspace = workspace;
    server
        .write(ChangeOp::Replace, "__workspace__")
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    Ok(server.workspace.clone())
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
        let id = page.id.clone();
        candidate
            .add_page(page)
            .map_err(|error| UseCaseError::Invalid(error.to_string()))?;
        imported_ids.insert(id.clone());
        order.push(id);
    }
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
