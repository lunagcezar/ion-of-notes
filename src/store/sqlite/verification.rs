//! Read-only SQLite backup verification against the persisted application model.

use super::{
    BASELINE_SCHEMA_VERSION, CLUSTER_CRDT_SCHEMA_VERSION, CLUSTER_PUBLICATION_SCHEMA_VERSION,
    LATEST_SCHEMA_VERSION, WorkspaceMeta, read_blocks, read_collab_versions, read_pages,
};
use crate::collab::CollabState;
use crate::model::FileUpload;
use crate::store::validate_history;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

/// Fields used to associate the database snapshot with external upload bodies.
pub(crate) struct BackupSnapshot {
    pub schema_version: u32,
    pub workspace_revision: u64,
    pub uploads: Vec<FileUpload>,
}

pub(crate) fn verify_backup(path: &Path) -> io::Result<BackupSnapshot> {
    if !path.metadata()?.is_file() {
        return Err(invalid_data("backup must be an existing database file"));
    }
    let mut database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| invalid_data(format!("open backup database: {error}")))?;
    let read = database.transaction().map_err(io::Error::other)?;
    let integrity: String = read
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|error| invalid_data(format!("SQLite integrity check: {error}")))?;
    if integrity != "ok" {
        return Err(invalid_data(format!("SQLite integrity check: {integrity}")));
    }

    let schema_version: Option<u32> = read
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .map_err(|error| invalid_data(format!("read application schema version: {error}")))?;
    let schema_version =
        schema_version.ok_or_else(|| invalid_data("missing application schema version"))?;
    if !(BASELINE_SCHEMA_VERSION..=LATEST_SCHEMA_VERSION).contains(&schema_version) {
        return Err(invalid_data(format!(
            "unsupported application schema version {schema_version}. Use a server compatible with this backup (supported schemas: {BASELINE_SCHEMA_VERSION}..={LATEST_SCHEMA_VERSION})"
        )));
    }
    if schema_version >= CLUSTER_PUBLICATION_SCHEMA_VERSION {
        read.prepare(
            "SELECT workspace_id, publication_id, event_json FROM cluster_publications LIMIT 0",
        )
        .map_err(|error| {
            invalid_data(format!(
                "required application table cluster_publications: {error}"
            ))
        })?;
    }
    if schema_version >= super::CLUSTER_MUTATION_SCHEMA_VERSION {
        read.prepare("SELECT workspace_id, member_id, mutation_id, outcome_json FROM cluster_mutations LIMIT 0")
            .map_err(|error| invalid_data(format!("required application table cluster_mutations: {error}")))?;
    }
    if schema_version >= CLUSTER_CRDT_SCHEMA_VERSION {
        read.prepare(
            "SELECT workspace_id, page_id, update_blob, updated_at FROM cluster_crdt_documents LIMIT 0",
        )
        .map_err(|error| {
            invalid_data(format!(
                "required application table cluster_crdt_documents: {error}"
            ))
        })?;
    }
    let json: String = read
        .query_row("SELECT json FROM workspace_meta WHERE id = 1", [], |row| {
            row.get(0)
        })
        .map_err(|error| invalid_data(format!("read workspace metadata: {error}")))?;
    let meta: WorkspaceMeta = serde_json::from_str(&json)
        .map_err(|error| invalid_data(format!("invalid workspace metadata: {error}")))?;
    verify_workspace_hierarchy(&read)?;
    verify_collaboration(&read)?;
    for table in [
        "accounts",
        "sessions",
        "email_tokens",
        "email_verified",
        "rate_limits",
    ] {
        read.prepare(&format!("SELECT * FROM {table} LIMIT 0"))
            .map_err(|error| {
                invalid_data(format!("required application table {table}: {error}"))
            })?;
    }
    Ok(BackupSnapshot {
        schema_version,
        workspace_revision: meta.version,
        uploads: meta.file_uploads,
    })
}

fn verify_workspace_hierarchy(database: &Connection) -> io::Result<()> {
    let pages = read_pages(database)
        .map_err(|error| invalid_data(format!("read workspace pages: {error}")))?;
    let page_parents = pages
        .iter()
        .map(|page| (page.id.as_str(), page.parent.as_deref()));
    if !is_rooted_forest(page_parents) {
        return Err(invalid_data(
            "invalid page hierarchy: missing parent, duplicate ID or cycle",
        ));
    }

    let pages: HashSet<&str> = pages.iter().map(|page| page.id.as_str()).collect();
    let blocks = read_blocks(database)
        .map_err(|error| invalid_data(format!("read workspace blocks: {error}")))?;
    for (page, blocks) in &blocks {
        let block_parents = blocks
            .iter()
            .map(|row| (row.block.id.as_str(), row.parent_id.as_deref()));
        if !pages.contains(page.as_str()) || !is_rooted_forest(block_parents) {
            return Err(invalid_data(format!(
                "invalid block hierarchy for page {page}"
            )));
        }
    }
    let mismatched_ids: bool = database.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_pages WHERE json_extract(json, '$.id') IS NOT id)
          OR EXISTS(SELECT 1 FROM workspace_blocks WHERE json_extract(json, '$.id') IS NOT id)",
        [],
        |row| row.get(0),
    ).map_err(io::Error::other)?;
    if mismatched_ids {
        return Err(invalid_data(
            "workspace row IDs disagree with their stored page or block IDs",
        ));
    }
    Ok(())
}

fn is_rooted_forest<'a>(links: impl Iterator<Item = (&'a str, Option<&'a str>)>) -> bool {
    let mut unique = HashSet::new();
    let mut children: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
    for (id, parent) in links {
        if !unique.insert(id) {
            return false;
        }
        children.entry(parent).or_default().push(id);
    }
    let mut reachable = children.remove(&None).unwrap_or_default();
    while let Some(id) = reachable.pop() {
        if let Some(branch) = children.remove(&Some(id)) {
            reachable.extend(branch);
        }
    }
    children.is_empty()
}

fn verify_collaboration(database: &Connection) -> io::Result<()> {
    let json: Option<String> = database
        .query_row("SELECT json FROM collab WHERE id = 1", [], |row| row.get(0))
        .optional()
        .map_err(|error| invalid_data(format!("read collaboration metadata: {error}")))?;
    let history = read_collab_versions(database)
        .map_err(|error| invalid_data(format!("read collaboration history: {error}")))?;
    if let Some(json) = json {
        let collab: CollabState = serde_json::from_str(&json)
            .map_err(|error| invalid_data(format!("invalid collaboration metadata: {error}")))?;
        let retained = if history.is_empty() {
            &collab.versions
        } else {
            &history
        };
        validate_history(&[], retained)?;
    } else if !history.is_empty() {
        return Err(invalid_data(
            "collaboration history has no collaboration metadata",
        ));
    }
    Ok(())
}

fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
