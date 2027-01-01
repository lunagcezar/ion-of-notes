//! SQLite adapters for workspace, collaboration and auth state (spec-039).
//!
//! The first slice stores the existing JSON documents in SQLite, so behavior
//! is preserved while the server gains a durable, transactional backend.
//! Normalized page/block tables are a later spec; the store ports stay the
//! same.

use crate::auth::{Account, ApiToken, AuthStore, EmailToken, EmailTokenPurpose, Session};
use crate::cluster::{ClusterMutationOutcome, ClusterPublication};
use crate::collab::{CollabState, PageSnapshot, PageVersion};
use crate::lock::LockExt;
use crate::model::{
    Block, CommentDto, DataSource, Database, FileUpload, Page, View, Workspace, WorkspaceCatalog,
    WorkspaceSettings, now_iso,
};
use crate::store::{
    ClusterCrdtChanges, ClusterDocumentStore, CollabStore, HistoryDelta, RateLimitHit,
    RateLimitStore, SnapshotStore, StoredHistory, StoredIdempotentResponse, WorkspaceStore,
    history_conflict, validate_history,
};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Statement, TransactionBehavior, params};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod verification;
pub(crate) use verification::{BackupSnapshot, verify_backup};

const BASELINE_SCHEMA_VERSION: u32 = 1;
const CLUSTER_PUBLICATION_SCHEMA_VERSION: u32 = 2;
const CLUSTER_MUTATION_SCHEMA_VERSION: u32 = 3;
const CLUSTER_CRDT_SCHEMA_VERSION: u32 = 4;
const API_TOKEN_SCHEMA_VERSION: u32 = 5;
const DESKTOP_CATALOG_SCHEMA_VERSION: u32 = 6;
const LATEST_SCHEMA_VERSION: u32 = DESKTOP_CATALOG_SCHEMA_VERSION;

/// SQLite adapter implementing all three persistence ports.
#[derive(Clone)]
pub struct SqliteStore {
    path: PathBuf,
    connection: Arc<Mutex<StoreConnection>>,
}

struct StoreConnection {
    database: Connection,
    history: Option<HistoryBaseline>,
}

struct HistoryBaseline {
    data_version: i64,
    versions: Vec<PageVersion>,
}

/// Workspace fields that are not pages. Pages live in their own table so a
/// one-page write does not serialize the whole workspace (spec-114).
#[derive(serde::Serialize, serde::Deserialize)]
struct WorkspaceMeta {
    name: String,
    version: u64,
    #[serde(default)]
    revision_digest: String,
    settings: WorkspaceSettings,
    #[serde(default)]
    databases: Vec<Database>,
    #[serde(default)]
    data_sources: Vec<DataSource>,
    #[serde(default)]
    views: Vec<View>,
    #[serde(default)]
    comments: Vec<CommentDto>,
    #[serde(default)]
    file_uploads: Vec<FileUpload>,
    #[serde(default)]
    assets: Vec<crate::model::ImageAsset>,
}

impl WorkspaceMeta {
    fn from_workspace(workspace: &Workspace) -> Self {
        Self {
            name: workspace.name.clone(),
            version: workspace.version,
            revision_digest: workspace.revision_digest.clone(),
            settings: workspace.settings.clone(),
            databases: workspace.databases.clone(),
            data_sources: workspace.data_sources.clone(),
            views: workspace.views.clone(),
            comments: workspace.comments.clone(),
            file_uploads: workspace.file_uploads.clone(),
            assets: workspace.assets.clone(),
        }
    }

    fn into_workspace(self, pages: Vec<Page>) -> Workspace {
        let mut workspace = Workspace::from_stored_parts(
            self.name,
            pages,
            self.version,
            self.settings,
            self.databases,
            self.data_sources,
            self.views,
            self.comments,
            self.file_uploads,
            self.assets,
        );
        workspace.revision_digest = self.revision_digest;
        workspace
    }
}

fn serialize_page(page: &Page) -> rusqlite::Result<String> {
    // Blocks live in their own table; the page row keeps only page metadata.
    let mut stored = page.clone();
    stored.blocks.clear();
    serde_json::to_string(&stored)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

fn serialize_block(block: &Block) -> rusqlite::Result<String> {
    // Children live in their own rows; keep the block's own fields only.
    let mut stored = block.clone();
    stored.children.clear();
    serde_json::to_string(&stored)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

fn write_meta(connection: &Connection, meta: &WorkspaceMeta, now: &str) -> rusqlite::Result<()> {
    let json = serde_json::to_string(meta)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    connection.execute(
        "INSERT INTO workspace_meta (id, json, updated_at) VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
        params![json, now],
    )?;
    Ok(())
}

fn write_page(
    connection: &Connection,
    page: &Page,
    position: usize,
    now: &str,
) -> rusqlite::Result<()> {
    let json = serialize_page(page)?;
    write_page_json(connection, &page.id, position, &json, now)
}

fn write_page_json(
    connection: &Connection,
    page_id: &str,
    position: usize,
    json: &str,
    now: &str,
) -> rusqlite::Result<()> {
    connection.execute(
        "INSERT INTO workspace_pages (id, position, json, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET
             position = excluded.position,
             json = excluded.json,
             updated_at = excluded.updated_at",
        params![page_id, position as i64, json, now],
    )?;
    Ok(())
}

fn write_block_row(
    connection: &Connection,
    page_id: &str,
    parent_id: Option<&str>,
    position: usize,
    block: &Block,
    now: &str,
) -> rusqlite::Result<()> {
    let json = serialize_block(block)?;
    connection.execute(
        "INSERT INTO workspace_blocks (id, page_id, parent_id, position, json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
             page_id = excluded.page_id,
             parent_id = excluded.parent_id,
             position = excluded.position,
             json = excluded.json,
             updated_at = excluded.updated_at",
        params![block.id, page_id, parent_id, position as i64, json, now],
    )?;
    Ok(())
}

fn write_blocks_recursive(
    connection: &Connection,
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
    now: &str,
) -> rusqlite::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        write_block_row(connection, page_id, parent_id, position, block, now)?;
        write_blocks_recursive(
            connection,
            page_id,
            Some(block.id.as_str()),
            &block.children,
            now,
        )?;
    }
    Ok(())
}

struct ExistingSqliteBlock {
    page_id: String,
    parent_id: Option<String>,
    position: i64,
    block: Block,
}

fn load_existing_blocks(
    connection: &Connection,
) -> rusqlite::Result<HashMap<String, ExistingSqliteBlock>> {
    let mut existing = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT id, page_id, parent_id, position, json FROM workspace_blocks
         ORDER BY page_id, position, id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (id, page_id, parent_id, position, json) = row?;
        let block: Block = serde_json::from_str(&json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;
        existing.insert(
            id,
            ExistingSqliteBlock {
                page_id,
                parent_id,
                position,
                block,
            },
        );
    }
    Ok(existing)
}

fn write_page_blocks_diff(
    connection: &Connection,
    page_id: &str,
    blocks: &[Block],
    now: &str,
) -> rusqlite::Result<()> {
    let mut existing: HashMap<String, ExistingSqliteBlock> = HashMap::new();
    {
        let mut statement = connection.prepare(
            "SELECT id, page_id, parent_id, position, json FROM workspace_blocks
             WHERE page_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement.query_map(params![page_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        for row in rows {
            let (id, page_id, parent_id, position, json) = row?;
            let block: Block = serde_json::from_str(&json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            existing.insert(
                id,
                ExistingSqliteBlock {
                    page_id,
                    parent_id,
                    position,
                    block,
                },
            );
        }
    }
    write_page_blocks_tree(connection, page_id, None, blocks, &mut existing, now)?;
    for id in existing.keys() {
        connection.execute("DELETE FROM workspace_blocks WHERE id = ?1", params![id])?;
    }
    Ok(())
}

fn write_page_blocks_tree(
    connection: &Connection,
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
    existing: &mut HashMap<String, ExistingSqliteBlock>,
    now: &str,
) -> rusqlite::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        if let Some(previous) = existing.remove(&block.id) {
            let same_slot = previous.page_id == page_id
                && previous.parent_id.as_deref() == parent_id
                && previous.position == position as i64;
            if block.same_stored_payload(&previous.block) {
                if !same_slot {
                    connection.execute(
                        "UPDATE workspace_blocks
                         SET page_id = ?1, parent_id = ?2, position = ?3, updated_at = ?4
                         WHERE id = ?5",
                        params![page_id, parent_id, position as i64, now, block.id],
                    )?;
                }
            } else {
                write_block_row(connection, page_id, parent_id, position, block, now)?;
            }
        } else {
            write_block_row(connection, page_id, parent_id, position, block, now)?;
        }
        write_page_blocks_tree(
            connection,
            page_id,
            Some(block.id.as_str()),
            &block.children,
            existing,
            now,
        )?;
    }
    Ok(())
}

fn delete_blocks_for_page(connection: &Connection, page_id: &str) -> rusqlite::Result<()> {
    connection.execute(
        "DELETE FROM workspace_blocks WHERE page_id = ?1",
        params![page_id],
    )?;
    Ok(())
}

fn delete_block_subtree(
    connection: &Connection,
    page_id: &str,
    block_id: &str,
) -> rusqlite::Result<()> {
    let mut stack = vec![block_id.to_string()];
    while let Some(id) = stack.pop() {
        let mut statement = connection
            .prepare("SELECT id FROM workspace_blocks WHERE page_id = ?1 AND parent_id = ?2")?;
        let children: Vec<String> = statement
            .query_map(params![page_id, id], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(statement);
        stack.extend(children);
        connection.execute(
            "DELETE FROM workspace_blocks WHERE page_id = ?1 AND id = ?2",
            params![page_id, id],
        )?;
    }
    Ok(())
}

fn find_block_slot<'a>(
    blocks: &'a [Block],
    id: &str,
    parent_id: Option<&str>,
) -> Option<(Option<String>, usize, &'a Block)> {
    for (position, block) in blocks.iter().enumerate() {
        if block.id == id {
            return Some((parent_id.map(str::to_string), position, block));
        }
        if let Some(found) = find_block_slot(&block.children, id, Some(block.id.as_str())) {
            return Some(found);
        }
    }
    None
}
fn write_all_pages(
    connection: &Connection,
    workspace: &Workspace,
    now: &str,
) -> rusqlite::Result<()> {
    let mut existing_pages: HashMap<String, (i64, String)> = HashMap::new();
    {
        let mut statement = connection.prepare("SELECT id, position, json FROM workspace_pages")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (id, position, json) = row?;
            existing_pages.insert(id, (position, json));
        }
    }
    let mut existing_blocks = load_existing_blocks(connection)?;
    for (position, page) in workspace.pages.iter().enumerate() {
        let desired = serialize_page(page)?;
        let unchanged = existing_pages
            .remove(&page.id)
            .is_some_and(|(old_position, old_json)| {
                old_position == position as i64 && old_json == desired
            });
        if !unchanged {
            write_page_json(connection, &page.id, position, &desired, now)?;
        }
        write_page_blocks_tree(
            connection,
            &page.id,
            None,
            &page.blocks,
            &mut existing_blocks,
            now,
        )?;
    }
    for id in existing_pages.keys() {
        connection.execute("DELETE FROM workspace_pages WHERE id = ?1", params![id])?;
    }
    for id in existing_blocks.keys() {
        connection.execute("DELETE FROM workspace_blocks WHERE id = ?1", params![id])?;
    }
    Ok(())
}

fn refresh_positions(connection: &Connection, workspace: &Workspace) -> rusqlite::Result<()> {
    for (position, page) in workspace.pages.iter().enumerate() {
        connection.execute(
            "UPDATE workspace_pages SET position = ?1 WHERE id = ?2",
            params![position as i64, page.id],
        )?;
    }
    Ok(())
}

fn validate_legacy_history(connection: &Connection, collab: &CollabState) -> rusqlite::Result<()> {
    let legacy: Option<String> = connection
        .query_row(
            "SELECT json FROM collab WHERE id = 1 AND NOT EXISTS (SELECT 1 FROM collab_versions)",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(json) = legacy {
        let previous: StoredHistory = serde_json::from_str(&json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;
        if !previous.versions.is_empty() {
            validate_history(&previous.versions, &collab.versions)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        }
    }
    Ok(())
}

fn write_collab(
    connection: &Connection,
    collab: &CollabState,
    now: &str,
    baseline: Option<&[PageVersion]>,
) -> rusqlite::Result<()> {
    if baseline.is_none() {
        validate_legacy_history(connection, collab)?;
    }
    let mut metadata = collab.clone();
    metadata.versions.clear();
    let json = serde_json::to_string(&metadata)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    connection.execute(
        "INSERT INTO collab (id, json, updated_at) VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
        params![json, now],
    )?;
    let Some(baseline) = baseline else {
        return sync_collab_versions(connection, &collab.versions);
    };
    let delta = HistoryDelta::between(baseline, &collab.versions)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    delete_history_versions(connection, delta.pruned.into_keys())?;
    let mut insert = connection.prepare_cached(INSERT_HISTORY_REVISION)?;
    for revision in delta.appended {
        insert_history_version(&mut insert, revision, encode_history_version(revision)?)?;
    }
    Ok(())
}

const INSERT_HISTORY_REVISION: &str =
    "INSERT INTO collab_versions (page_id, version, title, actor, updated_at, snapshot)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6)";

fn delete_history_versions<'a>(
    connection: &Connection,
    keys: impl IntoIterator<Item = (&'a str, u64)>,
) -> rusqlite::Result<()> {
    let mut delete = connection
        .prepare_cached("DELETE FROM collab_versions WHERE page_id = ?1 AND version = ?2")?;
    for (page_id, version) in keys {
        delete.execute(params![page_id, version as i64])?;
    }
    Ok(())
}

fn encode_history_version(version: &PageVersion) -> rusqlite::Result<&str> {
    version
        .snapshot
        .encoded()
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

fn insert_history_version(
    statement: &mut Statement<'_>,
    version: &PageVersion,
    snapshot: &str,
) -> rusqlite::Result<()> {
    statement.execute(params![
        version.page_id,
        version.version as i64,
        version.title,
        version.actor,
        version.updated_at,
        snapshot
    ])?;
    Ok(())
}

fn sync_collab_versions(connection: &Connection, versions: &[PageVersion]) -> rusqlite::Result<()> {
    let mut stored = HashSet::new();
    {
        let mut statement = connection.prepare("SELECT page_id, version FROM collab_versions")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64))
        })?;
        for row in rows {
            stored.insert(row?);
        }
    }
    let mut current = HashSet::with_capacity(versions.len());
    for version in versions {
        if !current.insert((version.page_id.clone(), version.version)) {
            return Err(revision_conflict("duplicate", version));
        }
    }
    delete_history_versions(
        connection,
        stored
            .difference(&current)
            .map(|(page_id, version)| (page_id.as_str(), *version)),
    )?;
    let mut matches_existing = connection.prepare_cached(
        "SELECT title = ?3 AND actor = ?4 AND updated_at = ?5 AND snapshot = ?6
         FROM collab_versions WHERE page_id = ?1 AND version = ?2",
    )?;
    let mut insert = connection.prepare_cached(INSERT_HISTORY_REVISION)?;
    for version in versions {
        let snapshot = encode_history_version(version)?;
        let values = params![
            version.page_id,
            version.version as i64,
            version.title,
            version.actor,
            version.updated_at,
            snapshot
        ];
        match matches_existing
            .query_row(values, |row| row.get::<_, bool>(0))
            .optional()?
        {
            Some(true) => {}
            Some(false) => return Err(revision_conflict("conflicting", version)),
            None => {
                insert_history_version(&mut insert, version, snapshot)?;
            }
        }
    }
    Ok(())
}

fn revision_conflict(reason: &str, revision: &PageVersion) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(history_conflict(reason, revision)))
}

fn read_collab_versions(connection: &Connection) -> rusqlite::Result<Vec<PageVersion>> {
    let mut statement = connection.prepare(
        "SELECT page_id, version, title, actor, updated_at, snapshot
         FROM collab_versions ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)? as u64,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
        ))
    })?;
    let mut versions = Vec::new();
    for row in rows {
        let (page_id, version, title, actor, updated_at, snapshot) = row?;
        let snapshot: PageSnapshot = serde_json::from_value(serde_json::Value::String(snapshot))
            .map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    5,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
        versions.push(PageVersion {
            version,
            page_id,
            title,
            actor,
            updated_at,
            snapshot: Arc::new(snapshot),
        });
    }
    Ok(versions)
}

fn read_pages(connection: &Connection) -> rusqlite::Result<Vec<Page>> {
    let mut statement =
        connection.prepare("SELECT json FROM workspace_pages ORDER BY position, id")?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    let mut pages = Vec::new();
    for row in rows {
        let json = row?;
        let page: Page = serde_json::from_str(&json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;
        pages.push(page);
    }
    Ok(pages)
}

struct StoredBlock {
    parent_id: Option<String>,
    position: i64,
    block: Block,
}

struct SqliteMarkerBlock {
    id: String,
    parent_id: Option<String>,
    position: i64,
    json: String,
}

/// Stable content markers for pages and their block rows (spec 561). SQLite
/// has no server-side digest helper, so the transaction reads the page and
/// block JSON rows and hashes them deterministically before only changed pages
/// are deserialized for a delta projection.
fn read_sqlite_page_markers(connection: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut by_page: HashMap<String, Vec<SqliteMarkerBlock>> = HashMap::new();
    {
        let mut statement = connection.prepare(
            "SELECT page_id, id, parent_id, position, json FROM workspace_blocks
             ORDER BY page_id, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                SqliteMarkerBlock {
                    id: row.get(1)?,
                    parent_id: row.get(2)?,
                    position: row.get(3)?,
                    json: row.get(4)?,
                },
            ))
        })?;
        for row in rows {
            let (page_id, block) = row?;
            by_page.entry(page_id).or_default().push(block);
        }
    }
    let mut statement = connection
        .prepare("SELECT id, position, json FROM workspace_pages ORDER BY position, id")?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut markers = Vec::new();
    for row in rows {
        let (page_id, position, json) = row?;
        let mut hasher = DefaultHasher::new();
        page_id.hash(&mut hasher);
        position.hash(&mut hasher);
        json.hash(&mut hasher);
        let blocks = by_page.remove(&page_id).unwrap_or_default();
        blocks.len().hash(&mut hasher);
        for block in blocks {
            block.id.hash(&mut hasher);
            block.parent_id.hash(&mut hasher);
            block.position.hash(&mut hasher);
            block.json.hash(&mut hasher);
        }
        markers.push((page_id, format!("{:x}", hasher.finish())));
    }
    Ok(markers)
}

fn read_sqlite_pages_by_ids(
    connection: &Connection,
    ids: &[String],
) -> rusqlite::Result<Vec<Page>> {
    let mut pages = Vec::with_capacity(ids.len());
    for id in ids {
        let json: Option<String> = connection
            .query_row(
                "SELECT json FROM workspace_pages WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(json) = json else {
            continue;
        };
        let mut page: Page = serde_json::from_str(&json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;
        let mut statement = connection.prepare(
            "SELECT parent_id, position, json FROM workspace_blocks
             WHERE page_id = ?1 ORDER BY position, id",
        )?;
        let rows = statement.query_map(params![id], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut blocks = Vec::new();
        for row in rows {
            let (parent_id, position, json) = row?;
            let block: Block = serde_json::from_str(&json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            blocks.push(StoredBlock {
                parent_id,
                position,
                block,
            });
        }
        attach_blocks(&mut page, blocks);
        pages.push(page);
    }
    Ok(pages)
}

fn read_blocks(connection: &Connection) -> rusqlite::Result<HashMap<String, Vec<StoredBlock>>> {
    let mut statement = connection.prepare(
        "SELECT page_id, parent_id, position, json FROM workspace_blocks
         ORDER BY page_id, position, id",
    )?;
    let rows = statement.query_map([], |row| {
        let page_id: String = row.get(0)?;
        let parent_id: Option<String> = row.get(1)?;
        let position: i64 = row.get(2)?;
        let json: String = row.get(3)?;
        let block: Block = serde_json::from_str(&json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                3,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;
        Ok((
            page_id,
            StoredBlock {
                parent_id,
                position,
                block,
            },
        ))
    })?;
    let mut by_page: HashMap<String, Vec<StoredBlock>> = HashMap::new();
    for row in rows {
        let (page_id, block) = row?;
        by_page.entry(page_id).or_default().push(block);
    }
    Ok(by_page)
}

fn attach_blocks(page: &mut Page, rows: Vec<StoredBlock>) {
    let mut children: HashMap<Option<String>, Vec<(i64, Block)>> = HashMap::new();
    for row in rows {
        children
            .entry(row.parent_id)
            .or_default()
            .push((row.position, row.block));
    }
    let mut visited = HashSet::new();
    page.blocks = build_block_level(None, &mut children, &mut visited);
}

fn build_block_level(
    parent: Option<&str>,
    children: &mut HashMap<Option<String>, Vec<(i64, Block)>>,
    visited: &mut HashSet<String>,
) -> Vec<Block> {
    let mut level = children
        .remove(&parent.map(str::to_string))
        .unwrap_or_default();
    level.sort_by_key(|(position, _)| *position);
    level
        .into_iter()
        .filter_map(|(_, mut block)| {
            if !visited.insert(block.id.clone()) {
                return None;
            }
            block.children = build_block_level(Some(&block.id), children, visited);
            Some(block)
        })
        .collect()
}

fn migrate_legacy(connection: &Connection) -> io::Result<()> {
    let has_meta: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_meta WHERE id = 1)",
            [],
            |row| row.get(0),
        )
        .map_err(io::Error::other)?;
    if has_meta {
        return Ok(());
    }
    let legacy: Option<String> = connection
        .query_row("SELECT json FROM workspace WHERE id = 1", [], |row| {
            row.get(0)
        })
        .optional()
        .map_err(io::Error::other)?;
    let Some(json) = legacy else {
        return Ok(());
    };
    let workspace: Workspace = serde_json::from_str(&json)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let now = now_iso();
    write_meta(connection, &WorkspaceMeta::from_workspace(&workspace), &now)
        .map_err(io::Error::other)?;
    write_all_pages(connection, &workspace, &now).map_err(io::Error::other)
}

/// Split pages written by older versions into `workspace_blocks` rows.
///
/// The operation is idempotent: after the first run, page rows no longer carry
/// blocks and the loop does nothing.
fn migrate_blocks(connection: &Connection) -> io::Result<()> {
    let now = now_iso();
    let mut statement = connection
        .prepare("SELECT id, position, json FROM workspace_pages ORDER BY position, id")
        .map_err(io::Error::other)?;
    let rows: Vec<(String, i64, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(io::Error::other)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(io::Error::other)?;
    drop(statement);
    for (page_id, position, json) in rows {
        let page: Page = serde_json::from_str(&json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if page.blocks.is_empty() {
            continue;
        }
        let has_blocks: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_blocks WHERE page_id = ?1)",
                params![page_id],
                |row| row.get(0),
            )
            .map_err(io::Error::other)?;
        if !has_blocks {
            write_blocks_recursive(connection, &page_id, None, &page.blocks, &now)
                .map_err(io::Error::other)?;
        }
        write_page(connection, &page, position as usize, &now).map_err(io::Error::other)?;
    }
    Ok(())
}

impl std::fmt::Debug for SqliteStore {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SqliteStore")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);

fn configure_journal(connection: &Connection) -> rusqlite::Result<()> {
    const RETRY_INTERVAL: Duration = Duration::from_millis(20);
    let started = Instant::now();
    loop {
        let remaining = SQLITE_BUSY_TIMEOUT.saturating_sub(started.elapsed());
        connection.busy_timeout(remaining.min(RETRY_INTERVAL))?;
        match connection.query_row("PRAGMA journal_mode = WAL", [], |row| {
            row.get::<_, String>(0)
        }) {
            Ok(_) => return connection.busy_timeout(SQLITE_BUSY_TIMEOUT),
            // SQLite can skip its busy handler during a journal lock upgrade.
            Err(error)
                if matches!(
                    error.sqlite_error_code(),
                    Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
                ) && started.elapsed() < SQLITE_BUSY_TIMEOUT =>
            {
                std::thread::sleep(
                    SQLITE_BUSY_TIMEOUT
                        .saturating_sub(started.elapsed())
                        .min(RETRY_INTERVAL),
                );
            }
            Err(error) => return Err(error),
        }
    }
}

fn initialize_schema(connection: &Connection) -> io::Result<()> {
    const SCHEMA: &str = "
         CREATE TABLE IF NOT EXISTS workspace (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             json TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS workspace_meta (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             json TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS workspace_pages (
             id TEXT PRIMARY KEY,
             position INTEGER NOT NULL,
             json TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS workspace_pages_position
             ON workspace_pages(position);
         CREATE TABLE IF NOT EXISTS workspace_blocks (
             id TEXT PRIMARY KEY,
             page_id TEXT NOT NULL,
             parent_id TEXT,
             position INTEGER NOT NULL,
             json TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS workspace_blocks_parent
             ON workspace_blocks(page_id, parent_id, position);
         CREATE TABLE IF NOT EXISTS collab (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             json TEXT NOT NULL,
             updated_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS collab_versions (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             page_id TEXT NOT NULL,
             version INTEGER NOT NULL,
             title TEXT NOT NULL,
             actor TEXT NOT NULL,
             updated_at TEXT NOT NULL,
             snapshot TEXT NOT NULL,
             UNIQUE(page_id, version)
         );
         CREATE TABLE IF NOT EXISTS accounts (
             id TEXT PRIMARY KEY,
             member_id TEXT NOT NULL,
             email TEXT NOT NULL UNIQUE,
             password_hash TEXT NOT NULL,
             created_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS sessions (
             token_hash TEXT PRIMARY KEY,
             member_id TEXT NOT NULL,
             created_at TEXT NOT NULL,
             expires_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS sessions_member
             ON sessions(member_id);
         CREATE TABLE IF NOT EXISTS rate_limits (
             key TEXT PRIMARY KEY,
             window_start INTEGER NOT NULL,
             count INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS email_tokens (
             token_hash TEXT PRIMARY KEY,
             email TEXT NOT NULL,
             purpose TEXT NOT NULL,
             created_at TEXT NOT NULL,
             expires_at TEXT NOT NULL,
             consumed_at TEXT
         );
         CREATE INDEX IF NOT EXISTS email_tokens_email ON email_tokens(email);
         CREATE TABLE IF NOT EXISTS email_verified (
             email TEXT PRIMARY KEY
         );";
    apply_sqlite_migrations(
        connection,
        &[
            (BASELINE_SCHEMA_VERSION, "baseline schema", SCHEMA),
            (
                CLUSTER_PUBLICATION_SCHEMA_VERSION,
                "cluster publication records",
                "CREATE TABLE IF NOT EXISTS cluster_publications (
                 sequence INTEGER PRIMARY KEY,
                 workspace_id TEXT NOT NULL,
                 publication_id TEXT NOT NULL,
                 event_json TEXT NOT NULL,
                 UNIQUE (workspace_id, publication_id)
             );
             CREATE INDEX IF NOT EXISTS cluster_publications_workspace
                 ON cluster_publications(workspace_id, sequence);",
            ),
            (
                CLUSTER_MUTATION_SCHEMA_VERSION,
                "cluster mutation outcomes",
                "CREATE TABLE IF NOT EXISTS cluster_mutations (
                    workspace_id TEXT NOT NULL,
                    member_id TEXT NOT NULL,
                    mutation_id TEXT NOT NULL,
                    outcome_json TEXT NOT NULL,
                    PRIMARY KEY (workspace_id, member_id, mutation_id)
                );",
            ),
            (
                CLUSTER_CRDT_SCHEMA_VERSION,
                "cluster collaborative documents",
                "CREATE TABLE IF NOT EXISTS cluster_crdt_documents (
                    workspace_id TEXT NOT NULL,
                    page_id TEXT NOT NULL,
                    update_blob BLOB NOT NULL,
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (workspace_id, page_id)
                );",
            ),
            (
                API_TOKEN_SCHEMA_VERSION,
                "scoped integration tokens",
                "CREATE TABLE IF NOT EXISTS api_tokens (
                    id TEXT PRIMARY KEY,
                    member_id TEXT NOT NULL,
                    name TEXT NOT NULL,
                    token_hash TEXT NOT NULL UNIQUE,
                    scopes_json TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    expires_at TEXT
                );
                CREATE INDEX IF NOT EXISTS api_tokens_member ON api_tokens(member_id);
                CREATE INDEX IF NOT EXISTS api_tokens_hash ON api_tokens(token_hash);",
            ),
            (
                DESKTOP_CATALOG_SCHEMA_VERSION,
                "desktop catalog metadata and inactive workspace snapshots",
                "CREATE TABLE IF NOT EXISTS desktop_catalog (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    active_id TEXT NOT NULL,
                    workspace_order TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS desktop_workspace_snapshots (
                    id TEXT PRIMARY KEY,
                    position INTEGER NOT NULL,
                    json TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS desktop_workspace_snapshots_position
                    ON desktop_workspace_snapshots(position);",
            ),
        ],
    )
}

fn apply_sqlite_migrations(
    connection: &Connection,
    migrations: &[(u32, &str, &str)],
) -> io::Result<()> {
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                description TEXT NOT NULL,
                applied_at TEXT NOT NULL
            );",
        )
        .map_err(io::Error::other)?;
    let current: u32 = connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(io::Error::other)?;
    let latest = migrations.iter().map(|entry| entry.0).max().unwrap_or(0);
    if current > latest {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("database schema version {current} is newer than supported version {latest}"),
        ));
    }
    let now = now_iso();
    for (version, description, sql) in migrations {
        if *version > current {
            connection.execute_batch(sql).map_err(io::Error::other)?;
            connection
                .execute(
                    "INSERT INTO schema_migrations (version, description, applied_at)
                     VALUES (?1, ?2, ?3)",
                    params![version, description, now],
                )
                .map_err(io::Error::other)?;
        }
    }
    Ok(())
}

impl SqliteStore {
    /// Open (or create) a SQLite database and its schema.
    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let context = |phase, error: io::Error| {
            io::Error::new(
                error.kind(),
                format!("SQLite {phase} for {}: {error}", path.display()),
            )
        };
        let sqlite_error = |phase, error: rusqlite::Error| {
            let kind = match error.sqlite_error_code() {
                Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => {
                    io::ErrorKind::InvalidData
                }
                _ => io::ErrorKind::Other,
            };
            context(phase, io::Error::new(kind, error))
        };
        let mut connection =
            Connection::open(&path).map_err(|error| sqlite_error("open", error))?;
        configure_journal(&connection).map_err(|error| sqlite_error("journal mode", error))?;
        connection
            .pragma_update(None, "foreign_keys", true)
            .map_err(|error| sqlite_error("enable foreign keys", error))?;
        // Acquire the write lock before reading any state used by migrations.
        // SQLite coordinates this transaction across both threads and processes.
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| sqlite_error("begin migrations", error))?;
        initialize_schema(&transaction).map_err(|error| context("schema migrations", error))?;
        migrate_legacy(&transaction)
            .map_err(|error| context("legacy workspace migration", error))?;
        migrate_blocks(&transaction).map_err(|error| context("block migration", error))?;
        transaction
            .commit()
            .map_err(|error| sqlite_error("commit migrations", error))?;
        Ok(Self {
            path,
            connection: Arc::new(Mutex::new(StoreConnection {
                database: connection,
                history: None,
            })),
        })
    }

    /// The database file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Persist a workspace snapshot (disambiguated inherent helper).
    pub fn persist_workspace(&self, workspace: &Workspace) -> io::Result<()> {
        <Self as WorkspaceStore>::persist(self, workspace)
    }

    /// Persist a collaboration snapshot (disambiguated inherent helper).
    pub fn persist_collab(&self, state: &CollabState) -> io::Result<()> {
        <Self as CollabStore>::persist(self, state)
    }

    /// Persist desktop catalog metadata plus inactive workspace snapshots. The
    /// active workspace itself lives in the normalized workspace tables.
    pub fn save_desktop_catalog(&self, catalog: &WorkspaceCatalog) -> io::Result<()> {
        let active_id = catalog
            .active()
            .map(|workspace| workspace.settings.id.clone())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "catalog is empty"))?;
        let order: Vec<String> = catalog
            .workspaces
            .iter()
            .map(|workspace| workspace.settings.id.clone())
            .collect();
        let order_json = serde_json::to_string(&order).map_err(io::Error::other)?;
        let now = now_iso();
        self.with_connection_mut(|connection| {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            transaction.execute(
                "INSERT INTO desktop_catalog (id, active_id, workspace_order, updated_at)
                 VALUES (1, ?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET
                    active_id = excluded.active_id,
                    workspace_order = excluded.workspace_order,
                    updated_at = excluded.updated_at",
                params![active_id, order_json, now],
            )?;
            let mut inactive = HashSet::new();
            for (position, workspace) in catalog.workspaces.iter().enumerate() {
                if workspace.settings.id == active_id {
                    continue;
                }
                inactive.insert(workspace.settings.id.clone());
                let json = serde_json::to_string(workspace)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                let existing: Option<(i64, String)> = transaction
                    .query_row(
                        "SELECT position, json FROM desktop_workspace_snapshots WHERE id = ?1",
                        params![workspace.settings.id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?;
                let unchanged = existing
                    .as_ref()
                    .is_some_and(|(stored_position, stored_json)| {
                        *stored_position == position as i64 && stored_json == &json
                    });
                if !unchanged {
                    transaction.execute(
                        "INSERT INTO desktop_workspace_snapshots
                            (id, position, json, updated_at)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(id) DO UPDATE SET
                            position = excluded.position,
                            json = excluded.json,
                            updated_at = excluded.updated_at",
                        params![workspace.settings.id, position as i64, json, now],
                    )?;
                }
            }
            let stored_ids: Vec<String> = {
                let mut statement =
                    transaction.prepare("SELECT id FROM desktop_workspace_snapshots")?;
                statement
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?
            };
            for id in stored_ids {
                if !inactive.contains(&id) {
                    transaction.execute(
                        "DELETE FROM desktop_workspace_snapshots WHERE id = ?1",
                        params![id],
                    )?;
                }
            }
            transaction.commit()
        })
    }

    /// Load the desktop catalog: active workspace from normalized tables and
    /// inactive workspaces from stored snapshots.
    pub fn load_desktop_catalog(&self) -> io::Result<Option<WorkspaceCatalog>> {
        let header: Option<(String, String)> = self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT active_id, workspace_order FROM desktop_catalog WHERE id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
        })?;
        let Some((active_id, order_json)) = header else {
            return Ok(None);
        };
        let order: Vec<String> = serde_json::from_str(&order_json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let active = self.load_workspace()?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "desktop catalog references an active workspace that is missing",
            )
        })?;
        if active.settings.id != active_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "desktop catalog active id {active_id} does not match stored workspace {}",
                    active.settings.id
                ),
            ));
        }
        let mut snapshots: HashMap<String, Workspace> = self.with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT id, json FROM desktop_workspace_snapshots ORDER BY position, id",
            )?;
            let rows = statement.query_map([], |row| {
                let id: String = row.get(0)?;
                let json: String = row.get(1)?;
                Ok((id, json))
            })?;
            let mut map = HashMap::new();
            for row in rows {
                let (id, json) = row?;
                let workspace: Workspace = serde_json::from_str(&json).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })?;
                map.insert(id, workspace);
            }
            Ok(map)
        })?;
        let mut workspaces = Vec::new();
        for id in order {
            if id == active_id {
                workspaces.push(active.clone());
            } else if let Some(workspace) = snapshots.remove(&id) {
                workspaces.push(workspace);
            }
        }
        if !workspaces
            .iter()
            .any(|workspace| workspace.settings.id == active_id)
        {
            workspaces.insert(0, active);
        }
        for (_, workspace) in snapshots {
            workspaces.push(workspace);
        }
        Ok(Some(WorkspaceCatalog {
            active_id,
            workspaces,
        }))
    }

    /// Read-only workspace/collaboration load for semantic restore validation
    /// without running migrations or modifying a staged backup (spec 0814).
    pub(crate) fn load_snapshot_read_only(
        path: &Path,
    ) -> io::Result<(Workspace, Option<CollabState>)> {
        let mut connection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(io::Error::other)?;
        let transaction = connection.transaction().map_err(io::Error::other)?;
        let meta_json: Option<String> = transaction
            .query_row("SELECT json FROM workspace_meta WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(io::Error::other)?;
        let meta_json = meta_json.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "workspace metadata is missing")
        })?;
        let meta: WorkspaceMeta = serde_json::from_str(&meta_json).map_err(io::Error::other)?;
        let mut pages = read_pages(&transaction).map_err(io::Error::other)?;
        let mut blocks = read_blocks(&transaction).map_err(io::Error::other)?;
        for page in &mut pages {
            attach_blocks(page, blocks.remove(&page.id).unwrap_or_default());
        }
        let collab_json: Option<String> = transaction
            .query_row("SELECT json FROM collab WHERE id = 1", [], |row| row.get(0))
            .optional()
            .map_err(io::Error::other)?;
        let collab = collab_json
            .map(|json| serde_json::from_str::<CollabState>(&json).map_err(io::Error::other))
            .transpose()?;
        transaction.commit().map_err(io::Error::other)?;
        Ok((meta.into_workspace(pages), collab))
    }

    /// Load the workspace document, if present, from one read transaction so
    /// metadata and page rows always come from one committed snapshot.
    pub fn load_workspace(&self) -> io::Result<Option<Workspace>> {
        self.with_connection_mut(|connection| {
            let transaction = connection.transaction()?;
            let meta_json: Option<String> = transaction
                .query_row("SELECT json FROM workspace_meta WHERE id = 1", [], |row| {
                    row.get(0)
                })
                .optional()?;
            let Some(meta_json) = meta_json else {
                transaction.commit()?;
                return Ok(None);
            };
            let meta: WorkspaceMeta = serde_json::from_str(&meta_json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let mut pages = read_pages(&transaction)?;
            let mut blocks = read_blocks(&transaction)?;
            for page in &mut pages {
                attach_blocks(page, blocks.remove(&page.id).unwrap_or_default());
            }
            transaction.commit()?;
            Ok(Some(meta.into_workspace(pages)))
        })
    }

    /// Load only changed/removed pages, metadata head and changed
    /// collaboration relative to a cached coherent projection (spec 561).
    pub fn load_cluster_projection_delta(
        &self,
        previous: &crate::store::ClusterRevisions,
        known_page_markers: &[crate::store::ClusterPageMarker],
    ) -> io::Result<Option<crate::store::ClusterProjectionDelta>> {
        let result = self.with_connection_mut(|connection| {
            let transaction = connection.transaction()?;
            let workspace_row: Option<(String, String)> = transaction
                .query_row(
                    "SELECT json, updated_at FROM workspace_meta WHERE id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let collab_row: Option<(String, String)> = transaction
                .query_row(
                    "SELECT json, updated_at FROM collab WHERE id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let (Some((workspace_json, workspace_updated)), Some((collab_json, collab_updated))) =
                (workspace_row, collab_row)
            else {
                transaction.commit()?;
                return Ok(None);
            };
            let meta: WorkspaceMeta = serde_json::from_str(&workspace_json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let revisions = parse_sqlite_cluster_revisions(
                &workspace_json,
                &workspace_updated,
                &collab_json,
                &collab_updated,
            )
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            let markers = read_sqlite_page_markers(&transaction)?;
            let current: HashMap<&str, &str> = markers
                .iter()
                .map(|(id, marker)| (id.as_str(), marker.as_str()))
                .collect();
            let known: HashMap<&str, &str> = known_page_markers
                .iter()
                .map(|entry| (entry.page_id.as_str(), entry.marker.as_str()))
                .collect();
            let changed_ids: Vec<String> = markers
                .iter()
                .filter(|(id, marker)| {
                    known
                        .get(id.as_str())
                        .is_none_or(|seen| *seen != marker.as_str())
                })
                .map(|(id, _)| id.clone())
                .collect();
            let mut removed_pages: Vec<String> = known
                .keys()
                .filter(|id| !current.contains_key(**id))
                .map(|id| (*id).to_string())
                .collect();
            removed_pages.sort();
            let page_order: Vec<String> = markers.iter().map(|(id, _)| id.clone()).collect();
            let marker_by_page = current;
            let pages = read_sqlite_pages_by_ids(&transaction, &changed_ids)?;
            let mut pages_by_id: HashMap<String, Page> = pages
                .into_iter()
                .map(|page| (page.id.clone(), page))
                .collect();
            let mut changed_pages = Vec::with_capacity(changed_ids.len());
            for id in &changed_ids {
                let Some(page) = pages_by_id.remove(id) else {
                    transaction.commit()?;
                    return Ok(None);
                };
                let marker = marker_by_page.get(id.as_str()).copied().unwrap_or("");
                changed_pages.push(crate::store::ClusterPageSnapshot {
                    page,
                    marker: marker.to_string(),
                });
            }
            let collaboration = if revisions.collaboration != previous.collaboration
                || revisions.collaboration_marker != previous.collaboration_marker
            {
                let mut state: CollabState =
                    serde_json::from_str(&collab_json).map_err(|error| {
                        rusqlite::Error::FromSqlConversionFailure(
                            0,
                            rusqlite::types::Type::Text,
                            Box::new(error),
                        )
                    })?;
                let versions = read_collab_versions(&transaction)?;
                if !versions.is_empty() {
                    state.versions = versions;
                }
                Some(state)
            } else {
                None
            };
            transaction.commit()?;
            Ok(Some(crate::store::ClusterProjectionDelta {
                workspace_head: meta.into_workspace(Vec::new()),
                page_order,
                changed_pages,
                removed_pages,
                collaboration,
                revisions,
            }))
        })?;
        Ok(result)
    }

    /// Load the collaboration document, including incrementally stored versions.
    pub fn load_collab(&self) -> io::Result<Option<CollabState>> {
        let snapshot = self.with_connection_mut(|connection| {
            let transaction = connection.transaction()?;
            let metadata: Option<String> = transaction
                .query_row("SELECT json FROM collab WHERE id = 1", [], |row| row.get(0))
                .optional()?;
            let snapshot = metadata
                .map(|json| read_collab_versions(&transaction).map(|versions| (json, versions)))
                .transpose()?;
            transaction.commit()?;
            Ok(snapshot)
        })?;
        let Some((json, versions)) = snapshot else {
            return Ok(None);
        };
        let mut state: CollabState = serde_json::from_str(&json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if !versions.is_empty() {
            state.versions = versions;
        }
        Ok(Some(state))
    }

    fn with_connection<T>(
        &self,
        operation: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> io::Result<T> {
        let connection = self.connection.lock_or_log();
        operation(&connection.database).map_err(io::Error::other)
    }

    fn with_connection_mut<T>(
        &self,
        operation: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
    ) -> io::Result<T> {
        let mut connection = self.connection.lock_or_log();
        operation(&mut connection.database).map_err(io::Error::other)
    }

    fn with_collab_write(
        &self,
        collab: &CollabState,
        now: &str,
        write: impl FnOnce(&Connection) -> rusqlite::Result<()>,
    ) -> io::Result<()> {
        let mut connection = self.connection.lock_or_log();
        let StoreConnection { database, history } = &mut *connection;
        let commit = || {
            // Check the baseline after acquiring the write lock so another
            // connection cannot change history before the delta is applied.
            let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let data_version =
                transaction.pragma_query_value(None, "data_version", |row| row.get(0))?;
            let baseline = history
                .as_ref()
                .filter(|baseline| baseline.data_version == data_version)
                .map(|baseline| baseline.versions.as_slice());
            write(&transaction)?;
            write_collab(&transaction, collab, now, baseline)?;
            transaction.commit()?;
            Ok::<_, rusqlite::Error>(data_version)
        };
        let data_version = commit().map_err(io::Error::other)?;
        *history = Some(HistoryBaseline {
            data_version,
            versions: collab.versions.clone(),
        });
        Ok(())
    }
}

impl RateLimitStore for SqliteStore {
    fn check(&self, key: &str, window_secs: u64, limit: u32, now: u64) -> io::Result<RateLimitHit> {
        if limit == 0 {
            return Ok(RateLimitHit {
                allowed: true,
                retry_after: 0,
            });
        }
        self.with_connection_mut(|connection| {
            let transaction =
                connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let row: Option<(u64, u32)> = transaction
                .query_row(
                    "SELECT window_start, count FROM rate_limits WHERE key = ?1",
                    params![key],
                    |row| Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u32)),
                )
                .optional()?;
            let (window_start, count) = match row {
                Some((window_start, count)) if now.saturating_sub(window_start) < window_secs => {
                    (window_start, count)
                }
                _ => (now, 0),
            };
            if count >= limit {
                transaction.commit()?;
                return Ok(RateLimitHit {
                    allowed: false,
                    retry_after: window_secs
                        .saturating_sub(now.saturating_sub(window_start))
                        .max(1),
                });
            }
            transaction.execute(
                "INSERT INTO rate_limits (key, window_start, count)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET
                     window_start = excluded.window_start,
                     count = excluded.count",
                params![key, window_start as i64, (count + 1) as i64],
            )?;
            transaction.commit()?;
            Ok(RateLimitHit {
                allowed: true,
                retry_after: 0,
            })
        })
    }
}

impl WorkspaceStore for SqliteStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        let meta = WorkspaceMeta::from_workspace(workspace);
        let now = now_iso();
        self.with_connection_mut(|connection| {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            write_meta(&transaction, &meta, &now)?;
            write_all_pages(&transaction, workspace, &now)?;
            transaction.commit()
        })?;
        Ok(())
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        self.load_workspace()
    }
}

impl CollabStore for SqliteStore {
    fn persist(&self, state: &CollabState) -> io::Result<()> {
        self.with_collab_write(state, &now_iso(), |_| Ok(()))
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        self.load_collab()
    }
}

fn write_snapshot_scope(
    connection: &Connection,
    workspace: &Workspace,
    page_id: Option<&str>,
    block_id: Option<&str>,
    now: &str,
) -> rusqlite::Result<()> {
    let meta = WorkspaceMeta::from_workspace(workspace);
    write_meta(connection, &meta, now)?;
    match (page_id, block_id) {
        (None, _) => write_all_pages(connection, workspace, now),
        (Some(page_id), None) => {
            let existing_position: Option<i64> = connection
                .query_row(
                    "SELECT position FROM workspace_pages WHERE id = ?1",
                    params![page_id],
                    |row| row.get(0),
                )
                .optional()?;
            let page_position = workspace.pages.iter().position(|page| page.id == page_id);
            match page_position {
                Some(position) => {
                    let page = &workspace.pages[position];
                    write_page(connection, page, position, now)?;
                    write_page_blocks_diff(connection, page_id, &page.blocks, now)?;
                }
                None => {
                    delete_blocks_for_page(connection, page_id)?;
                    connection.execute(
                        "DELETE FROM workspace_pages WHERE id = ?1",
                        params![page_id],
                    )?;
                }
            }
            let new_position = page_position.map(|position| position as i64);
            if existing_position != new_position {
                refresh_positions(connection, workspace)?;
            }
            Ok(())
        }
        (Some(page_id), Some(block_id)) => {
            let Some(page_position) = workspace.pages.iter().position(|page| page.id == page_id)
            else {
                return Ok(());
            };
            let page = &workspace.pages[page_position];
            write_page(connection, page, page_position, now)?;
            match find_block_slot(&page.blocks, block_id, None) {
                Some((parent_id, position, block)) => {
                    let existing: Option<(String, Option<String>, i64, String)> = connection
                        .query_row(
                            "SELECT page_id, parent_id, position, json
                             FROM workspace_blocks WHERE id = ?1",
                            params![block_id],
                            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                        )
                        .optional()?;
                    let same_stored = existing
                        .as_ref()
                        .map(|(_, _, _, json)| serde_json::from_str::<Block>(json))
                        .transpose()
                        .map_err(|error| {
                            rusqlite::Error::FromSqlConversionFailure(
                                0,
                                rusqlite::types::Type::Text,
                                Box::new(error),
                            )
                        })?
                        .is_some_and(|previous| block.same_stored_payload(&previous));
                    let same_slot = existing.as_ref().is_some_and(|(page, parent, pos, _)| {
                        page == page_id && parent == &parent_id && *pos == position as i64
                    });
                    if same_stored {
                        if !same_slot {
                            connection.execute(
                                "UPDATE workspace_blocks
                                 SET page_id = ?1, parent_id = ?2, position = ?3, updated_at = ?4
                                 WHERE id = ?5",
                                params![page_id, parent_id, position as i64, now, block_id],
                            )?;
                        }
                    } else {
                        write_block_row(
                            connection,
                            page_id,
                            parent_id.as_deref(),
                            position,
                            block,
                            now,
                        )?;
                    }
                }
                None => delete_block_subtree(connection, page_id, block_id)?,
            }
            Ok(())
        }
    }
}

fn write_mutation_outcome(
    connection: &Connection,
    workspace_id: &str,
    outcome: &ClusterMutationOutcome,
) -> rusqlite::Result<()> {
    let json = serde_json::to_string(outcome)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    connection.execute(
        "INSERT INTO cluster_mutations (workspace_id, member_id, mutation_id, outcome_json)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(workspace_id, member_id, mutation_id)
         DO UPDATE SET outcome_json = excluded.outcome_json",
        params![
            workspace_id,
            outcome.identity.member_id,
            outcome.identity.id,
            json
        ],
    )?;
    Ok(())
}

impl SnapshotStore for SqliteStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        self.persist_with_outcome(workspace, collab, None, None, None)
    }

    fn persist_page(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
    ) -> io::Result<()> {
        self.persist_with_outcome(workspace, collab, Some(page_id), None, None)
    }

    fn persist_block(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
        block_id: &str,
    ) -> io::Result<()> {
        self.persist_with_outcome(workspace, collab, Some(page_id), Some(block_id), None)
    }

    fn persist_with_outcome(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: Option<&str>,
        block_id: Option<&str>,
        outcome: Option<&ClusterMutationOutcome>,
    ) -> io::Result<()> {
        let now = now_iso();
        self.with_collab_write(collab, &now, |transaction| {
            write_snapshot_scope(transaction, workspace, page_id, block_id, &now)?;
            if let Some(outcome) = outcome {
                write_mutation_outcome(transaction, &workspace.settings.id, outcome)?;
            }
            Ok(())
        })
    }

    fn load_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<ClusterMutationOutcome>> {
        let json: Option<String> = self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT outcome_json FROM cluster_mutations
                     WHERE workspace_id = ?1 AND member_id = ?2 AND mutation_id = ?3",
                    params![workspace_id, member_id, mutation_id],
                    |row| row.get(0),
                )
                .optional()
        })?;
        json.map(|json| serde_json::from_str(&json).map_err(io::Error::other))
            .transpose()
    }

    fn store_mutation_outcome(
        &self,
        workspace_id: &str,
        outcome: &ClusterMutationOutcome,
    ) -> io::Result<()> {
        self.with_connection(|connection| write_mutation_outcome(connection, workspace_id, outcome))
    }

    fn load_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<StoredIdempotentResponse>> {
        let key = format!("idempotent:{mutation_id}");
        let json: Option<String> = self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT outcome_json FROM cluster_mutations
                     WHERE workspace_id = ?1 AND member_id = ?2 AND mutation_id = ?3",
                    params![workspace_id, member_id, key],
                    |row| row.get(0),
                )
                .optional()
        })?;
        json.map(|json| serde_json::from_str(&json).map_err(io::Error::other))
            .transpose()
    }

    fn store_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
        response: &StoredIdempotentResponse,
    ) -> io::Result<()> {
        let key = format!("idempotent:{mutation_id}");
        let json = serde_json::to_string(response).map_err(io::Error::other)?;
        self.with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO cluster_mutations
                 (workspace_id, member_id, mutation_id, outcome_json)
                 VALUES (?1, ?2, ?3, ?4)",
                params![workspace_id, member_id, key, json],
            )?;
            Ok(())
        })
    }

    fn delete_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<()> {
        let key = format!("idempotent:{mutation_id}");
        self.with_connection(|connection| {
            connection.execute(
                "DELETE FROM cluster_mutations
                 WHERE workspace_id = ?1 AND member_id = ?2 AND mutation_id = ?3",
                params![workspace_id, member_id, key],
            )?;
            Ok(())
        })
    }

    fn prune_idempotent_responses(
        &self,
        workspace_id: &str,
        older_than_unix: u64,
    ) -> io::Result<usize> {
        let cutoff = i64::try_from(older_than_unix).unwrap_or(i64::MAX);
        self.with_connection_mut(|connection| {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            transaction.execute(
                "UPDATE cluster_mutations AS candidate
                 SET outcome_json = json_set(outcome_json, '$.created_at', COALESCE(
                     (SELECT NULLIF(CAST(json_extract(peer.outcome_json, '$.created_at') AS INTEGER), 0)
                      FROM cluster_mutations AS peer
                      WHERE peer.workspace_id = candidate.workspace_id
                        AND peer.member_id = candidate.member_id
                        AND peer.mutation_id = CASE
                            WHEN candidate.mutation_id LIKE 'idempotent:%'
                            THEN substr(candidate.mutation_id, 12)
                            ELSE 'idempotent:' || candidate.mutation_id
                        END),
                     unixepoch()))
                 WHERE workspace_id = ?1
                   AND mutation_id NOT LIKE 'crdt-%'
                   AND COALESCE(CAST(json_extract(outcome_json, '$.created_at') AS INTEGER), 0) = 0",
                params![workspace_id],
            )?;
            let count = transaction.execute(
                "DELETE FROM cluster_mutations
                 WHERE workspace_id = ?1
                   AND mutation_id NOT LIKE 'crdt-%'
                   AND CAST(json_extract(outcome_json, '$.created_at') AS INTEGER) <= ?2
                   AND (mutation_id LIKE 'idempotent:%' OR NOT EXISTS (
                       SELECT 1 FROM cluster_publications WHERE workspace_id = ?1
                   ))",
                params![workspace_id, cutoff],
            )?;
            transaction.commit()?;
            Ok(count)
        })
    }
}

impl ClusterDocumentStore for SqliteStore {
    fn persist_cluster_documents(
        &self,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        let now = now_iso();
        let event = serde_json::to_string(&publication.event).map_err(io::Error::other)?;
        let encoded_outcome = outcome
            .map(serde_json::to_string)
            .transpose()
            .map_err(io::Error::other)?;
        self.with_collab_write(collab, &now, |transaction| {
            if let Some(workspace) = workspace {
                write_meta(transaction, &WorkspaceMeta::from_workspace(workspace), &now)?;
                write_all_pages(transaction, workspace, &now)?;
                // A complete workspace snapshot defines which collaborative
                // documents still belong to this workspace.
                transaction.execute(
                    "DELETE FROM cluster_crdt_documents
                     WHERE workspace_id = ?1
                       AND page_id NOT IN (SELECT id FROM workspace_pages)",
                    params![workspace_id],
                )?;
            }
            apply_crdt_changes(transaction, workspace_id, crdt, &now)?;
            transaction.execute(
                "INSERT INTO cluster_publications (workspace_id, publication_id, event_json)
                 VALUES (?1, ?2, ?3)",
                params![workspace_id, publication.id, event],
            )?;
            if let Some((outcome, json)) = outcome.zip(encoded_outcome) {
                transaction.execute(
                    "INSERT INTO cluster_mutations (workspace_id, member_id, mutation_id, outcome_json)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![workspace_id, outcome.identity.member_id, outcome.identity.id, json],
                )?;
            }
            Ok(())
        })
    }

    fn cluster_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        id: &str,
    ) -> io::Result<Option<ClusterMutationOutcome>> {
        let json: Option<String> = self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT outcome_json FROM cluster_mutations
                 WHERE workspace_id = ?1 AND member_id = ?2 AND mutation_id = ?3",
                    params![workspace_id, member_id, id],
                    |row| row.get(0),
                )
                .optional()
        })?;
        json.map(|json| serde_json::from_str(&json).map_err(io::Error::other))
            .transpose()
    }

    fn pending_cluster_publications(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> io::Result<Vec<ClusterPublication>> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let records = self.with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT publication_id, event_json FROM cluster_publications
                 WHERE workspace_id = ?1 ORDER BY sequence LIMIT ?2",
            )?;
            statement
                .query_map(params![workspace_id, limit], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
        })?;
        records
            .into_iter()
            .map(|(id, json)| ClusterPublication::from_storage(id, &json))
            .collect()
    }

    fn acknowledge_cluster_publication(&self, workspace_id: &str, id: &str) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "DELETE FROM cluster_publications WHERE workspace_id = ?1 AND publication_id = ?2",
                params![workspace_id, id],
            )?;
            Ok(())
        })
    }

    fn load_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<Vec<u8>>> {
        self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT update_blob FROM cluster_crdt_documents
                     WHERE workspace_id = ?1 AND page_id = ?2",
                    params![workspace_id, page_id],
                    |row| row.get(0),
                )
                .optional()
        })
    }

    fn persist_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        let now = now_iso();
        self.with_connection(|connection| {
            connection.execute(
                "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(workspace_id, page_id) DO UPDATE SET
                     update_blob = excluded.update_blob,
                     updated_at = excluded.updated_at",
                params![workspace_id, page_id, update, now],
            )?;
            Ok(())
        })
    }

    fn cluster_revisions(&self) -> io::Result<Option<crate::store::ClusterRevisions>> {
        let rows: SqliteClusterRevisionRows =
            self.with_connection(read_sqlite_cluster_revision_rows)?;
        let Some(((workspace_json, workspace_updated), (collab_json, collab_updated))) = rows
        else {
            return Ok(None);
        };
        parse_sqlite_cluster_revisions(
            &workspace_json,
            &workspace_updated,
            &collab_json,
            &collab_updated,
        )
        .map(Some)
    }

    fn load_cluster_projection(
        &self,
    ) -> io::Result<Option<crate::store::ClusterProjectionSnapshot>> {
        let rows = self.with_connection_mut(|connection| {
            let transaction = connection.transaction()?;
            let workspace_row: Option<(String, String)> = transaction
                .query_row(
                    "SELECT json, updated_at FROM workspace_meta WHERE id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let collab_row: Option<(String, String)> = transaction
                .query_row(
                    "SELECT json, updated_at FROM collab WHERE id = 1",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let (Some((workspace_json, workspace_updated)), Some((collab_json, collab_updated))) =
                (workspace_row, collab_row)
            else {
                transaction.commit()?;
                return Ok(None);
            };
            let meta: WorkspaceMeta = serde_json::from_str(&workspace_json).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            let mut pages = read_pages(&transaction)?;
            let mut blocks = read_blocks(&transaction)?;
            for page in &mut pages {
                attach_blocks(page, blocks.remove(&page.id).unwrap_or_default());
            }
            let versions = read_collab_versions(&transaction)?;
            let page_markers = read_sqlite_page_markers(&transaction)?
                .into_iter()
                .map(|(page_id, marker)| crate::store::ClusterPageMarker { page_id, marker })
                .collect();
            transaction.commit()?;
            Ok(Some((
                meta.into_workspace(pages),
                versions,
                page_markers,
                workspace_json,
                workspace_updated,
                collab_json,
                collab_updated,
            )))
        })?;
        let Some((
            workspace,
            versions,
            page_markers,
            workspace_json,
            workspace_updated,
            collab_json,
            collab_updated,
        )) = rows
        else {
            return Ok(None);
        };
        let mut collaboration: CollabState = serde_json::from_str(&collab_json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if !versions.is_empty() {
            collaboration.versions = versions;
        }
        let revisions = parse_sqlite_cluster_revisions(
            &workspace_json,
            &workspace_updated,
            &collab_json,
            &collab_updated,
        )?;
        Ok(Some(crate::store::ClusterProjectionSnapshot {
            snapshot: crate::store::ClusterSnapshot {
                workspace,
                collaboration,
            },
            revisions,
            page_markers,
        }))
    }

    fn load_cluster_projection_delta(
        &self,
        previous: &crate::store::ClusterRevisions,
        known_page_markers: &[crate::store::ClusterPageMarker],
    ) -> io::Result<Option<crate::store::ClusterProjectionDelta>> {
        SqliteStore::load_cluster_projection_delta(self, previous, known_page_markers)
    }

    fn cluster_crdt_documents(&self, workspace_id: &str) -> io::Result<Vec<(String, Vec<u8>)>> {
        self.with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT page_id, update_blob FROM cluster_crdt_documents
                 WHERE workspace_id = ?1 ORDER BY page_id",
            )?;
            statement
                .query_map(params![workspace_id], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
    }
}

fn apply_crdt_changes(
    connection: &Connection,
    workspace_id: &str,
    crdt: &ClusterCrdtChanges,
    now: &str,
) -> rusqlite::Result<()> {
    for page_id in &crdt.removed {
        connection.execute(
            "DELETE FROM cluster_crdt_documents WHERE workspace_id = ?1 AND page_id = ?2",
            params![workspace_id, page_id],
        )?;
    }
    for (page_id, update) in &crdt.documents {
        connection.execute(
            "INSERT INTO cluster_crdt_documents (workspace_id, page_id, update_blob, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(workspace_id, page_id) DO UPDATE SET
                 update_blob = excluded.update_blob,
                 updated_at = excluded.updated_at",
            params![workspace_id, page_id, update, now],
        )?;
    }
    Ok(())
}

impl AuthStore for SqliteStore {
    fn member_sessions(&self, member_id: &str) -> io::Result<Vec<Session>> {
        self.with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT token_hash, created_at, expires_at FROM sessions WHERE member_id = ?1",
            )?;
            statement
                .query_map(params![member_id], |row| {
                    Ok(Session {
                        token_hash: row.get(0)?,
                        member_id: member_id.to_string(),
                        created_at: row.get(1)?,
                        expires_at: row.get(2)?,
                    })
                })?
                .collect()
        })
    }

    fn delete_account(&self, member_id: &str) -> io::Result<()> {
        self.with_connection_mut(|connection| {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            transaction.execute(
                "DELETE FROM sessions WHERE member_id = ?1",
                params![member_id],
            )?;
            transaction.execute(
                "DELETE FROM api_tokens WHERE member_id = ?1",
                params![member_id],
            )?;
            transaction.execute(
                "DELETE FROM accounts WHERE member_id = ?1",
                params![member_id],
            )?;
            transaction.commit()
        })
    }

    fn find_account(&self, email: &str) -> io::Result<Option<Account>> {
        self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT id, member_id, email, password_hash, created_at
                     FROM accounts WHERE email = ?1 COLLATE NOCASE",
                    params![email],
                    |row| {
                        Ok(Account {
                            id: row.get(0)?,
                            member_id: row.get(1)?,
                            email: row.get(2)?,
                            password_hash: row.get(3)?,
                            created_at: row.get(4)?,
                        })
                    },
                )
                .optional()
        })
    }

    fn upsert_account(&self, account: &Account) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "INSERT INTO accounts (id, member_id, email, password_hash, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(email) DO UPDATE SET
                     member_id = excluded.member_id,
                     password_hash = excluded.password_hash,
                     created_at = excluded.created_at",
                params![
                    account.id,
                    account.member_id,
                    account.email,
                    account.password_hash,
                    account.created_at
                ],
            )
        })?;
        Ok(())
    }

    fn save_session(&self, session: &Session) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "INSERT INTO sessions (token_hash, member_id, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(token_hash) DO UPDATE SET
                     member_id = excluded.member_id,
                     expires_at = excluded.expires_at",
                params![
                    session.token_hash,
                    session.member_id,
                    session.created_at,
                    session.expires_at
                ],
            )
        })?;
        Ok(())
    }

    fn find_session(&self, token_hash: &str) -> io::Result<Option<Session>> {
        self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT token_hash, member_id, created_at, expires_at
                     FROM sessions WHERE token_hash = ?1",
                    params![token_hash],
                    |row| {
                        Ok(Session {
                            token_hash: row.get(0)?,
                            member_id: row.get(1)?,
                            created_at: row.get(2)?,
                            expires_at: row.get(3)?,
                        })
                    },
                )
                .optional()
        })
    }

    fn delete_session(&self, token_hash: &str) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "DELETE FROM sessions WHERE token_hash = ?1",
                params![token_hash],
            )
        })?;
        Ok(())
    }

    fn delete_member_sessions(&self, member_id: &str) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "DELETE FROM sessions WHERE member_id = ?1",
                params![member_id],
            )
        })?;
        Ok(())
    }

    fn prune_sessions(&self, now: &str) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute("DELETE FROM sessions WHERE expires_at <= ?1", params![now])
        })?;
        Ok(())
    }

    fn save_api_token(&self, token: &ApiToken) -> io::Result<()> {
        let scopes = serde_json::to_string(&token.scopes).map_err(io::Error::other)?;
        self.with_connection(|connection| {
            connection.execute(
                "INSERT INTO api_tokens
                    (id, member_id, name, token_hash, scopes_json, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                    member_id = excluded.member_id,
                    name = excluded.name,
                    token_hash = excluded.token_hash,
                    scopes_json = excluded.scopes_json,
                    created_at = excluded.created_at,
                    expires_at = excluded.expires_at",
                params![
                    token.id,
                    token.member_id,
                    token.name,
                    token.token_hash,
                    scopes,
                    token.created_at,
                    token.expires_at
                ],
            )
        })?;
        Ok(())
    }

    fn find_api_token(&self, token_hash: &str) -> io::Result<Option<ApiToken>> {
        self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT id, member_id, name, token_hash, scopes_json, created_at, expires_at
                     FROM api_tokens WHERE token_hash = ?1",
                    params![token_hash],
                    |row| {
                        let scopes: String = row.get(4)?;
                        Ok(ApiToken {
                            id: row.get(0)?,
                            member_id: row.get(1)?,
                            name: row.get(2)?,
                            token_hash: row.get(3)?,
                            scopes: serde_json::from_str(&scopes).unwrap_or_default(),
                            created_at: row.get(5)?,
                            expires_at: row.get(6)?,
                        })
                    },
                )
                .optional()
        })
    }

    fn list_api_tokens(&self, member_id: &str) -> io::Result<Vec<ApiToken>> {
        self.with_connection(|connection| {
            let mut statement = connection.prepare(
                "SELECT id, member_id, name, token_hash, scopes_json, created_at, expires_at
                 FROM api_tokens WHERE member_id = ?1 ORDER BY created_at, id",
            )?;
            statement
                .query_map(params![member_id], |row| {
                    let scopes: String = row.get(4)?;
                    Ok(ApiToken {
                        id: row.get(0)?,
                        member_id: row.get(1)?,
                        name: row.get(2)?,
                        token_hash: row.get(3)?,
                        scopes: serde_json::from_str(&scopes).unwrap_or_default(),
                        created_at: row.get(5)?,
                        expires_at: row.get(6)?,
                    })
                })?
                .collect()
        })
    }

    fn delete_api_token(&self, member_id: &str, token_id: &str) -> io::Result<bool> {
        let changed = self.with_connection(|connection| {
            connection.execute(
                "DELETE FROM api_tokens WHERE member_id = ?1 AND id = ?2",
                params![member_id, token_id],
            )
        })?;
        Ok(changed > 0)
    }

    fn delete_member_api_tokens(&self, member_id: &str) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "DELETE FROM api_tokens WHERE member_id = ?1",
                params![member_id],
            )
        })?;
        Ok(())
    }

    fn save_email_token(&self, token: &EmailToken) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "INSERT INTO email_tokens
                    (token_hash, email, purpose, created_at, expires_at, consumed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(token_hash) DO UPDATE SET
                    email = excluded.email,
                    purpose = excluded.purpose,
                    created_at = excluded.created_at,
                    expires_at = excluded.expires_at,
                    consumed_at = excluded.consumed_at",
                params![
                    token.token_hash,
                    token.email,
                    token.purpose.as_str(),
                    token.created_at,
                    token.expires_at,
                    token.consumed_at
                ],
            )
        })?;
        Ok(())
    }

    fn consume_email_token(
        &self,
        token_hash: &str,
        purpose: EmailTokenPurpose,
        now: &str,
    ) -> io::Result<Option<EmailToken>> {
        self.with_connection(|connection| {
            let changed = connection.execute(
                "UPDATE email_tokens SET consumed_at = ?1
                 WHERE token_hash = ?2 AND purpose = ?3
                   AND consumed_at IS NULL AND expires_at > ?1",
                params![now, token_hash, purpose.as_str()],
            )?;
            if changed == 0 {
                return Ok(None);
            }
            let token = connection.query_row(
                "SELECT token_hash, email, purpose, created_at, expires_at, consumed_at
                 FROM email_tokens WHERE token_hash = ?1",
                params![token_hash],
                |row| {
                    let purpose_text: String = row.get(2)?;
                    Ok(EmailToken {
                        token_hash: row.get(0)?,
                        email: row.get(1)?,
                        purpose: EmailTokenPurpose::parse(&purpose_text)
                            .unwrap_or(EmailTokenPurpose::VerifyEmail),
                        created_at: row.get(3)?,
                        expires_at: row.get(4)?,
                        consumed_at: row.get(5)?,
                    })
                },
            )?;
            Ok(Some(token))
        })
    }

    fn prune_email_tokens(&self, now: &str) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "DELETE FROM email_tokens WHERE expires_at <= ?1 OR consumed_at IS NOT NULL",
                params![now],
            )
        })?;
        Ok(())
    }

    fn email_verified(&self, email: &str) -> io::Result<bool> {
        self.with_connection(|connection| {
            connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM email_verified WHERE email = ?1 COLLATE NOCASE)",
                params![email],
                |row| row.get::<_, i64>(0),
            )
        })
        .map(|value| value != 0)
    }

    fn set_email_verified(&self, email: &str) -> io::Result<()> {
        self.with_connection(|connection| {
            connection.execute(
                "INSERT OR IGNORE INTO email_verified (email) VALUES (?1)",
                params![email.to_lowercase()],
            )
        })?;
        Ok(())
    }
}
type SqliteClusterRevisionRows = Option<((String, String), (String, String))>;

fn read_sqlite_cluster_revision_rows(
    connection: &Connection,
) -> rusqlite::Result<SqliteClusterRevisionRows> {
    let workspace_row: Option<(String, String)> = connection
        .query_row(
            "SELECT json, updated_at FROM workspace_meta WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let collab_row: Option<(String, String)> = connection
        .query_row(
            "SELECT json, updated_at FROM collab WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(workspace_row.zip(collab_row))
}

fn parse_sqlite_cluster_revisions(
    workspace_json: &str,
    workspace_updated: &str,
    collab_json: &str,
    collab_updated: &str,
) -> io::Result<crate::store::ClusterRevisions> {
    fn hash_json(json: &str) -> u64 {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        json.hash(&mut hasher);
        hasher.finish()
    }
    let parse = |json: &str| -> io::Result<(u64, String)> {
        let value: serde_json::Value = serde_json::from_str(json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let version = value
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        Ok((version, format!("{}:{:x}", json.len(), hash_json(json))))
    };
    let (workspace, workspace_hash) = parse(workspace_json)?;
    let (collaboration, collaboration_hash) = parse(collab_json)?;
    Ok(crate::store::ClusterRevisions {
        workspace,
        collaboration,
        workspace_marker: format!("{workspace_updated}:{workspace_hash}"),
        collaboration_marker: format!("{collab_updated}:{collaboration_hash}"),
    })
}
