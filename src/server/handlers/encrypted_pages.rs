//! Single write path for revisioned encrypted page snapshots.

use super::super::error::{HandlerError, HandlerResult};
use super::super::{Connection, contract::CODE_CONFLICT};
use crate::collab::CollabState;
use crate::model::{EncryptedBlob, EncryptedE2eePage, now_iso};

/// Validate and store one encrypted page snapshot with optimistic revisioning.
///
/// Private workspace-key pages and MLS-managed shared pages share this one
/// page namespace and write path (spec 0653).
pub(super) fn write_encrypted_page(
    state: &mut CollabState,
    connection: &Connection,
    page_id: &str,
    expected_revision: u64,
    blob: &EncryptedBlob,
) -> HandlerResult<EncryptedE2eePage> {
    blob.validate_structure()
        .map_err(|error| HandlerError::validation(error.to_string()))?;
    let revision = state
        .e2ee_pages
        .get(page_id)
        .map(|record| record.revision)
        .unwrap_or_default();
    if revision != expected_revision {
        return Err(HandlerError::new(
            409,
            CODE_CONFLICT,
            "encrypted page revision changed",
        ));
    }
    let revision = revision
        .checked_add(1)
        .ok_or_else(|| HandlerError::new(409, CODE_CONFLICT, "page revision exhausted"))?;
    let record = EncryptedE2eePage {
        page_id: page_id.to_owned(),
        revision,
        blob: blob.clone(),
        updated_at: now_iso(),
        updated_by: connection.member_id.clone(),
    };
    state.e2ee_pages.insert(page_id.to_owned(), record.clone());
    Ok(record)
}
