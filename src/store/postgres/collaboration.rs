//! Collaboration metadata and incremental history persistence.

use crate::collab::CollabState;
use crate::model::now_iso;
use crate::store::StoredHistory;
use postgres::Transaction;
use std::collections::HashMap;
use std::io;

struct StoredRevisionMeta {
    title: String,
    actor: String,
    updated_at: String,
    snapshot_hash: String,
}

pub(super) fn write_collab(
    transaction: &mut Transaction<'_>,
    collab: &CollabState,
) -> io::Result<()> {
    // Serialize writers even when the singleton collaboration row is absent.
    transaction
        .batch_execute("LOCK TABLE collab IN SHARE ROW EXCLUSIVE MODE")
        .map_err(io::Error::other)?;
    let existing_metadata_json = match transaction
        .query_opt("SELECT json FROM collab WHERE id = 1", &[])
        .map_err(io::Error::other)?
    {
        Some(row) => Some(row.get::<_, String>(0)),
        None => None,
    };
    let legacy_versions = match &existing_metadata_json {
        Some(json) => {
            serde_json::from_str::<StoredHistory>(json)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?
                .versions
        }
        None => Vec::new(),
    };
    // Compare retained revisions using metadata plus a stored SHA-256 of the
    // snapshot. Previous-schema nodes may leave the hash column NULL, so
    // COALESCE falls back to hashing only those legacy rows in the database.
    let existing_rows = transaction
        .query(
            "SELECT page_id, version, title, actor, updated_at,
                    COALESCE(
                        snapshot_sha256,
                        encode(sha256(convert_to(snapshot, 'UTF8')), 'hex')
                    )
             FROM collab_versions",
            &[],
        )
        .map_err(io::Error::other)?;
    let mut existing = HashMap::new();
    for row in existing_rows {
        let page_id: String = row.get(0);
        let version = u64::try_from(row.get::<_, i64>(1)).unwrap_or(0);
        existing.insert(
            (page_id, version),
            StoredRevisionMeta {
                title: row.get(2),
                actor: row.get(3),
                updated_at: row.get(4),
                snapshot_hash: row.get(5),
            },
        );
    }
    let had_stored_rows = !existing.is_empty();
    if !had_stored_rows {
        crate::store::validate_history(&legacy_versions, &collab.versions)?;
    } else {
        // Detect duplicate incoming keys without constructing a second full
        // history map of parsed snapshots.
        crate::store::validate_history(&[], &collab.versions)?;
    }

    let mut metadata = collab.clone();
    metadata.versions.clear();
    if let Some(existing_json) = &existing_metadata_json {
        let existing_value: serde_json::Value = serde_json::from_str(existing_json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let existing_version = existing_value
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        if metadata.version <= existing_version {
            let mut existing: CollabState = serde_json::from_str(existing_json)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            existing.versions.clear();
            if existing != metadata {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "collaboration write must advance the authoritative revision: stored {}, incoming {}",
                        existing_version, metadata.version
                    ),
                ));
            }
        }
    }
    let json = serde_json::to_string(&metadata).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO collab (id, json, updated_at) VALUES (1, $1, $2)
             ON CONFLICT (id) DO UPDATE SET json = EXCLUDED.json, updated_at = EXCLUDED.updated_at",
            &[&json, &now_iso()],
        )
        .map_err(io::Error::other)?;

    let mut incoming = Vec::with_capacity(collab.versions.len());
    for revision in &collab.versions {
        let key = (revision.page_id.clone(), revision.version);
        if let Some(stored) = existing.remove(&key) {
            let snapshot_hash = revision
                .snapshot
                .sha256_hex()
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.message()))?;
            if stored.title != revision.title
                || stored.actor != revision.actor
                || stored.updated_at != revision.updated_at
                || stored.snapshot_hash != snapshot_hash
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "conflicting history revision {} for page {}",
                        revision.version, revision.page_id
                    ),
                ));
            }
            continue;
        }
        incoming.push(revision);
    }
    for (page_id, version) in existing.keys() {
        transaction
            .execute(
                "DELETE FROM collab_versions WHERE page_id = $1 AND version = $2",
                &[page_id, &(*version as i64)],
            )
            .map_err(io::Error::other)?;
    }
    for revision in incoming {
        let snapshot = revision
            .snapshot
            .encoded()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.message()))?;
        let snapshot_hash = revision
            .snapshot
            .sha256_hex()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.message()))?
            .to_string();
        transaction
            .execute(
                "INSERT INTO collab_versions
                    (page_id, version, title, actor, updated_at, snapshot, snapshot_sha256)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (page_id, version) DO NOTHING",
                &[
                    &revision.page_id,
                    &(revision.version as i64),
                    &revision.title,
                    &revision.actor,
                    &revision.updated_at,
                    &snapshot,
                    &snapshot_hash,
                ],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}

pub(super) fn read_collab<C: postgres::GenericClient>(
    client: &mut C,
) -> io::Result<Option<CollabState>> {
    let row = client
        .query_opt("SELECT json FROM collab WHERE id = 1", &[])
        .map_err(io::Error::other)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let json: String = row.get(0);
    let mut collab: CollabState = serde_json::from_str(&json)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let rows = client
        .query(
            "SELECT page_id, version, title, actor, updated_at, snapshot,
                    COALESCE(
                        snapshot_sha256,
                        encode(sha256(convert_to(snapshot, 'UTF8')), 'hex')
                    )
             FROM collab_versions ORDER BY id",
            &[],
        )
        .map_err(io::Error::other)?;
    if !rows.is_empty() {
        let mut versions = Vec::with_capacity(rows.len());
        for row in rows {
            let version: i64 = row.get(1);
            let snapshot_json: String = row.get(5);
            let snapshot_hash: String = row.get(6);
            let snapshot = crate::collab::PageSnapshot::from_encoded_with_sha256(
                snapshot_json.into_boxed_str(),
                snapshot_hash,
            );
            versions.push(crate::collab::PageVersion {
                page_id: row.get(0),
                version: version as u64,
                title: row.get(2),
                actor: row.get(3),
                updated_at: row.get(4),
                snapshot: std::sync::Arc::new(snapshot),
            });
        }
        collab.versions = versions;
    }
    Ok(Some(collab))
}
