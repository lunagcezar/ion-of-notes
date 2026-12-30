//! Page and search use cases.

use super::super::events::DomainEvent;
use crate::collab::ChangeOp;
use crate::model::{Page, PageDraft};

use super::super::WorkspaceServer;
use super::UseCaseError;

/// One page by id.
pub(in crate::server) fn get_page(
    server: &WorkspaceServer,
    id: &str,
) -> Result<Page, UseCaseError> {
    server
        .workspace
        .page(id)
        .cloned()
        .ok_or_else(|| UseCaseError::NotFound("page not found".to_string()))
}

/// Create a page, record its first version, persist and emit the event.
pub(in crate::server) fn create_page(
    server: &mut WorkspaceServer,
    draft: PageDraft,
) -> Result<Page, UseCaseError> {
    let title = draft.title.trim().to_string();
    if title.is_empty() {
        return Err(UseCaseError::Invalid(
            "page title must not be empty".to_string(),
        ));
    }
    if let Some(parent) = draft.parent.as_deref()
        && server.workspace.page(parent).is_none()
    {
        return Err(UseCaseError::Invalid("unknown parent page".to_string()));
    }
    let icon = draft.icon;
    let parent = draft.parent;
    let mut page = Page::new(uuid::Uuid::new_v4().to_string(), title, icon);
    page.parent = parent.clone();
    page.created_by = server.current_actor();
    if let Some(parent_id) = parent.as_deref()
        && let Some(parent_page) = server.workspace.page_mut(parent_id)
    {
        parent_page.append_subpage(&page.id);
    }
    server
        .workspace
        .add_page(page.clone())
        .map_err(|error| UseCaseError::Invalid(error.to_string()))?;
    let page_id = page.id.clone();
    let actor = server.current_actor();
    server.collab.record_version(&page, &actor);
    server.prepare_mutation_response(201, &page);
    server
        .write(ChangeOp::Create, &page_id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::PageCreated {
        page_id,
        parent: page.parent.clone(),
    });
    Ok(page)
}

/// Replace one page and emit the content or lock event.
pub(in crate::server) fn update_page(
    server: &mut WorkspaceServer,
    id: &str,
    mut page: Page,
) -> Result<Page, UseCaseError> {
    page.id = id.to_string();
    let previous = server.workspace.page(id).cloned();
    let was_locked = server
        .workspace
        .page(id)
        .map(|existing| existing.locked)
        .unwrap_or(false);
    {
        let Some(slot) = server.workspace.page_mut(id) else {
            return Err(UseCaseError::NotFound("page not found".to_string()));
        };
        *slot = page.clone();
    }
    if let Some(previous) = &previous {
        crate::model::rebase_comments_between_pages(
            &mut server.workspace.comments,
            previous,
            &page,
        );
    }
    let actor = server.current_actor();
    server.collab.record_version(&page, &actor);
    server.prepare_mutation_response(200, &page);
    server
        .write_page(ChangeOp::Update, id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    if was_locked != page.locked {
        server.notify(DomainEvent::PageLockChanged {
            page_id: id.to_string(),
            locked: page.locked,
        });
    } else {
        server.notify(DomainEvent::PageContentUpdated {
            page_id: id.to_string(),
        });
    }
    Ok(page)
}

/// Move a page under a new parent (or root), rejecting cycles and unknown
/// destinations; records a version and persists the updated tree.
pub(in crate::server) fn move_page(
    server: &mut WorkspaceServer,
    id: &str,
    parent: Option<&str>,
) -> Result<Page, UseCaseError> {
    let Some(existing) = server.workspace.page(id).cloned() else {
        return Err(UseCaseError::NotFound("page not found".to_string()));
    };
    if let Some(parent_id) = parent {
        if server.workspace.page(parent_id).is_none() {
            return Err(UseCaseError::Invalid("unknown parent page".to_string()));
        }
        if parent_id == id
            || server
                .workspace
                .subtree_ids(id)
                .iter()
                .any(|descendant| descendant == parent_id)
        {
            return Err(UseCaseError::Invalid(
                "a page cannot be moved under itself or its descendants".to_string(),
            ));
        }
    }
    if !server.workspace.move_page(id, parent) {
        return Err(UseCaseError::Invalid("could not move page".to_string()));
    }
    let moved = server
        .workspace
        .page(id)
        .cloned()
        .ok_or_else(|| UseCaseError::NotFound("page not found".to_string()))?;
    let actor = server.current_actor();
    let _ = existing;
    server.collab.record_version(&moved, &actor);
    server.prepare_mutation_response(200, &moved);
    server
        .write(ChangeOp::Update, id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::PageMoved {
        page_id: id.to_string(),
    });
    Ok(moved)
}

/// Delete a page, its descendants and emit the event.
pub(in crate::server) fn delete_page(
    server: &mut WorkspaceServer,
    id: &str,
) -> Result<Vec<String>, UseCaseError> {
    let removed = server
        .workspace
        .remove_page(id)
        .map_err(|error| UseCaseError::NotFound(error.to_string()))?;
    server.prepare_mutation_response(200, &removed);
    server
        .write(ChangeOp::Delete, id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::PageDeleted {
        page_id: id.to_string(),
    });
    Ok(removed)
}

/// Version history for one page, newest first.
pub(in crate::server) fn page_versions(
    server: &WorkspaceServer,
    id: &str,
) -> Vec<crate::collab::PageVersion> {
    server.collab.versions_for(id)
}
