//! Page and search use cases.

use super::super::events::DomainEvent;
use crate::collab::ChangeOp;
use crate::model::{Page, PageDraft};

use super::super::WorkspaceServer;
use super::UseCaseError;
use crate::model::Block;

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
    if let Some(parent) = draft.parent.as_deref() {
        let Some(parent_page) = server.workspace.page(parent) else {
            return Err(UseCaseError::Invalid("unknown parent page".to_string()));
        };
        if parent_page.trashed {
            return Err(UseCaseError::Invalid(
                "cannot create a page under a trashed parent".to_string(),
            ));
        }
    }
    let icon = draft.icon;
    let parent = draft.parent;
    let mut page = Page::new(uuid::Uuid::new_v4().to_string(), title, icon);
    page.parent = parent.clone();
    page.created_by = server.current_actor();
    let page = server
        .prepare_page_mutation(None, page)
        .map_err(UseCaseError::Invalid)?
        .page;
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
        .write_structural(ChangeOp::Create, &page_id)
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
    let previous = server
        .workspace
        .page(id)
        .cloned()
        .ok_or_else(|| UseCaseError::NotFound("page not found".to_string()))?;
    if page.edit_revision != previous.edit_revision {
        return Err(UseCaseError::Invalid(format!(
            "stale page revision: expected {} but server is at {}",
            page.edit_revision, previous.edit_revision
        )));
    }
    if page.parent != previous.parent {
        return Err(UseCaseError::Invalid(
            "change a page parent with the move endpoint".to_string(),
        ));
    }
    if page.trashed != previous.trashed {
        return Err(UseCaseError::Invalid(
            "change page trash state with the trash or restore endpoint".to_string(),
        ));
    }
    let page = server
        .prepare_page_mutation(Some(&previous), page)
        .map_err(UseCaseError::Invalid)?
        .page;
    let was_locked = previous.locked;
    {
        let Some(slot) = server.workspace.page_mut(id) else {
            return Err(UseCaseError::NotFound("page not found".to_string()));
        };
        *slot = page.clone();
    }
    crate::model::rebase_comments_between_pages(&mut server.workspace.comments, &previous, &page);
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
        let Some(parent_page) = server.workspace.page(parent_id) else {
            return Err(UseCaseError::Invalid("unknown parent page".to_string()));
        };
        if parent_page.trashed {
            return Err(UseCaseError::Invalid(
                "cannot move a page under a trashed parent".to_string(),
            ));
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
    let candidate = server
        .workspace
        .page(id)
        .cloned()
        .ok_or_else(|| UseCaseError::NotFound("page not found".to_string()))?;
    let moved = server
        .prepare_page_mutation(Some(&existing), candidate)
        .map_err(UseCaseError::Invalid)?
        .page;
    if let Some(slot) = server.workspace.page_mut(id) {
        *slot = moved.clone();
    }
    let actor = server.current_actor();
    let _ = existing;
    server.collab.record_version(&moved, &actor);
    server.prepare_mutation_response(200, &moved);
    server
        .write_structural(ChangeOp::Update, id)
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
        .write_structural(ChangeOp::Delete, id)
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

fn reidentify_blocks(blocks: &mut [Block], page_id: &str, parent: Option<&str>) {
    for block in blocks {
        let id = format!("{page_id}-{}", uuid::Uuid::new_v4());
        block.id = id.clone();
        block.parent_block = parent.map(str::to_string);
        reidentify_blocks(&mut block.children, page_id, Some(&id));
    }
}

/// Duplicate one page with fresh block and row identities (spec 0767).
pub(in crate::server) fn duplicate_page(
    server: &mut WorkspaceServer,
    id: &str,
) -> Result<Page, UseCaseError> {
    let Some(source) = server.workspace.page(id).cloned() else {
        return Err(UseCaseError::NotFound("page not found".to_string()));
    };
    if source.locked || source.trashed {
        return Err(UseCaseError::Invalid(
            "a locked or trashed page cannot be duplicated".to_string(),
        ));
    }
    let new_id = uuid::Uuid::new_v4().to_string();
    let mut copy = source;
    copy.id.clone_from(&new_id);
    copy.edit_revision = server.collab.initial_page_edit_revision(&new_id);
    copy.title = format!("{} (copy)", copy.title);
    copy.favorite = false;
    copy.created_by = server.current_actor();
    reidentify_blocks(&mut copy.blocks, &new_id, None);
    for row in &mut copy.rows {
        row.id = uuid::Uuid::new_v4().to_string();
    }
    copy.comments.clear();
    let copy = server
        .prepare_page_mutation(None, copy)
        .map_err(UseCaseError::Invalid)?
        .page;
    if let Some(parent_id) = copy.parent.clone()
        && let Some(parent) = server.workspace.page_mut(&parent_id)
    {
        parent.append_subpage(&new_id);
    }
    server
        .workspace
        .add_page(copy.clone())
        .map_err(|error| UseCaseError::Invalid(error.to_string()))?;
    let actor = server.current_actor();
    server.collab.record_version(&copy, &actor);
    server.prepare_mutation_response(201, &copy);
    server
        .write_structural(ChangeOp::Create, &new_id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::PageCreated {
        page_id: new_id,
        parent: copy.parent.clone(),
    });
    Ok(copy)
}

/// Move a page subtree to the trash (spec 0768).
pub(in crate::server) fn trash_page(
    server: &mut WorkspaceServer,
    id: &str,
) -> Result<Vec<String>, UseCaseError> {
    if server.workspace.page(id).is_none() {
        return Err(UseCaseError::NotFound("page not found".to_string()));
    }
    let before = server.workspace.clone();
    let ids = server.workspace.trash_page(id);
    let actor = server.current_actor();
    for page in &server.workspace.pages {
        let changed = before.page(&page.id).is_none_or(|old| old != page);
        if changed {
            server.collab.record_version(page, &actor);
        }
    }
    server.prepare_mutation_response(200, &ids);
    server
        .write_structural(ChangeOp::Update, id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::PageDeleted {
        page_id: id.to_string(),
    });
    Ok(ids)
}

/// Restore a trashed page subtree (spec 0768).
pub(in crate::server) fn restore_page(
    server: &mut WorkspaceServer,
    id: &str,
) -> Result<Vec<String>, UseCaseError> {
    if server.workspace.page(id).is_none() {
        return Err(UseCaseError::NotFound("page not found".to_string()));
    }
    let before = server.workspace.clone();
    let ids = server.workspace.restore_page(id);
    let actor = server.current_actor();
    for page in &server.workspace.pages {
        let changed = before.page(&page.id).is_none_or(|old| old != page);
        if changed {
            server.collab.record_version(page, &actor);
        }
    }
    server.prepare_mutation_response(200, &ids);
    server
        .write_structural(ChangeOp::Update, id)
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::PageContentUpdated {
        page_id: id.to_string(),
    });
    Ok(ids)
}

/// Reorder the page list to the exact supplied permutation (spec 0767).
///
/// The complete permutation is validated before any page collection is moved
/// so a rejected request cannot partially drop pages (spec 0776).
pub(in crate::server) fn reorder_pages(
    server: &mut WorkspaceServer,
    ids: Vec<String>,
) -> Result<Vec<String>, UseCaseError> {
    let page_count = server.workspace.pages.len();
    if ids.len() != page_count {
        return Err(UseCaseError::Invalid(
            "page order must list every page exactly once".to_string(),
        ));
    }
    let mut unique = std::collections::HashSet::with_capacity(ids.len());
    if !ids.iter().all(|id| unique.insert(id.as_str())) {
        return Err(UseCaseError::Invalid(
            "page order contains an unknown or duplicate page".to_string(),
        ));
    }
    let mut positions = std::collections::HashMap::with_capacity(page_count);
    for (index, page) in server.workspace.pages.iter().enumerate() {
        positions.insert(page.id.as_str(), index);
    }
    let mut order = Vec::with_capacity(page_count);
    for id in &ids {
        let Some(index) = positions.get(id.as_str()).copied() else {
            return Err(UseCaseError::Invalid(
                "page order contains an unknown or duplicate page".to_string(),
            ));
        };
        order.push(index);
    }
    let mut slots: Vec<Option<Page>> = server.workspace.pages.drain(..).map(Some).collect();
    let ordered: Vec<Page> = order
        .into_iter()
        .map(|index| slots[index].take().expect("validated page index"))
        .collect();
    server.workspace.replace_pages(ordered);
    server.prepare_mutation_response(200, &ids);
    server
        .write_structural(ChangeOp::Update, "__page_order__")
        .map_err(|error| UseCaseError::Storage(error.to_string()))?;
    server.notify(DomainEvent::PageContentUpdated {
        page_id: "__page_order__".to_string(),
    });
    Ok(ids)
}
