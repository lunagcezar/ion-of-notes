//! Workspace metadata, page/block row persistence and coherent readers.

use crate::model::{
    Block, CommentDto, DataSource, Database, FileUpload, Page, View, Workspace, WorkspaceSettings,
    now_iso,
};
use postgres::Transaction;
use std::collections::{HashMap, HashSet};
use std::io;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct WorkspaceMeta {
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
    pub(super) fn from_workspace(workspace: &Workspace) -> Self {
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

pub(super) fn write_meta(
    transaction: &mut Transaction<'_>,
    meta: &WorkspaceMeta,
) -> io::Result<()> {
    let json = serde_json::to_string(meta).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO workspace_meta (id, json, updated_at) VALUES (1, $1, $2)
             ON CONFLICT (id) DO UPDATE SET json = EXCLUDED.json, updated_at = EXCLUDED.updated_at",
            &[&json, &now_iso()],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

pub(super) fn write_page(
    transaction: &mut Transaction<'_>,
    page: &Page,
    position: usize,
) -> io::Result<()> {
    let mut stored = page.clone();
    stored.blocks.clear();
    let json = serde_json::to_string(&stored).map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO workspace_pages (id, position, json, updated_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (id) DO UPDATE SET
                 position = EXCLUDED.position,
                 json = EXCLUDED.json,
                 updated_at = EXCLUDED.updated_at",
            &[&page.id, &(position as i64), &json, &now_iso()],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

fn stored_page_json(page: &Page) -> io::Result<String> {
    let mut stored = page.clone();
    stored.blocks.clear();
    serde_json::to_string(&stored).map_err(io::Error::other)
}

#[derive(serde::Serialize)]
struct StoredBlockJson<'a> {
    object: &'a str,
    id: &'a str,
    kind: &'a crate::model::BlockKind,
    text: &'a str,
    rich_text: &'a [crate::model::RichText],
    checked: bool,
    collapsed: bool,
    children: &'a [Block],
    parent_block: Option<&'a str>,
    created_time: &'a str,
    created_by: Option<&'a str>,
    last_edited_time: &'a str,
    last_edited_by: Option<&'a str>,
    in_trash: bool,
    unsupported_type: Option<&'a str>,
    table_width: Option<u32>,
    has_column_header: bool,
    has_row_header: bool,
    cells: &'a [Vec<crate::model::RichText>],
    child_page_title: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<&'a crate::model::ImageBlock>,
    #[serde(skip_serializing_if = "crate::model::BlockColors::is_default")]
    colors: &'a crate::model::BlockColors,
    reactions: &'a [crate::model::BlockReaction],
}

fn stored_block_json(block: &Block) -> io::Result<String> {
    let mut bytes = Vec::new();
    serialize_stored_block(block, &mut bytes)?;
    String::from_utf8(bytes).map_err(io::Error::other)
}

const COPY_CHUNK_BYTES: usize = 1 << 20;
const BLOCK_UPSERT_BATCH_ROWS: usize = 1_000;

struct BlockRow {
    id: String,
    page_id: String,
    parent_id: Option<String>,
    position: i64,
    json: String,
}

fn copy_field(buffer: &mut Vec<u8>, value: &str) {
    for byte in value.as_bytes() {
        match byte {
            b'\\' => buffer.extend_from_slice(b"\\\\"),
            b'\t' => buffer.extend_from_slice(b"\\t"),
            b'\n' => buffer.extend_from_slice(b"\\n"),
            b'\r' => buffer.extend_from_slice(b"\\r"),
            _ => buffer.push(*byte),
        }
    }
}

fn copy_json_bytes(buffer: &mut Vec<u8>, value: &[u8]) {
    for &byte in value {
        match byte {
            b'\\' => buffer.extend_from_slice(b"\\\\"),
            b'\t' => buffer.extend_from_slice(b"\\t"),
            b'\n' => buffer.extend_from_slice(b"\\n"),
            b'\r' => buffer.extend_from_slice(b"\\r"),
            _ => buffer.push(byte),
        }
    }
}

fn copy_optional_field(buffer: &mut Vec<u8>, value: Option<&str>) {
    match value {
        Some(value) => copy_field(buffer, value),
        None => buffer.extend_from_slice(b"\\N"),
    }
}

fn flush_copy_buffer<W: std::io::Write>(writer: &mut W, buffer: &mut Vec<u8>) -> io::Result<()> {
    if !buffer.is_empty() {
        writer.write_all(buffer).map_err(io::Error::other)?;
        buffer.clear();
    }
    Ok(())
}

fn serialize_stored_block(block: &Block, out: &mut Vec<u8>) -> io::Result<()> {
    let stored = StoredBlockJson {
        object: &block.object,
        id: &block.id,
        kind: &block.kind,
        text: &block.text,
        rich_text: &block.rich_text,
        checked: block.checked,
        collapsed: block.collapsed,
        children: &[],
        parent_block: block.parent_block.as_deref(),
        created_time: &block.created_time,
        created_by: block.created_by.as_deref(),
        last_edited_time: &block.last_edited_time,
        last_edited_by: block.last_edited_by.as_deref(),
        in_trash: block.in_trash,
        unsupported_type: block.unsupported_type.as_deref(),
        table_width: block.table_width,
        has_column_header: block.has_column_header,
        has_row_header: block.has_row_header,
        cells: &block.cells,
        child_page_title: block.child_page_title.as_deref(),
        image: block.image.as_ref(),
        colors: &block.colors,
        reactions: &block.reactions,
    };
    serde_json::to_writer(out, &stored).map_err(io::Error::other)
}

fn collect_baseline_blocks<'a>(blocks: &'a [Block], out: &mut HashMap<&'a str, &'a Block>) {
    for block in blocks {
        out.insert(block.id.as_str(), block);
        collect_baseline_blocks(&block.children, out);
    }
}

fn copy_desired_blocks_tree<W: std::io::Write>(
    writer: &mut W,
    buffer: &mut Vec<u8>,
    json: &mut Vec<u8>,
    baseline: &HashMap<&str, &Block>,
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
) -> io::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        copy_field(buffer, &block.id);
        buffer.push(b'\t');
        copy_field(buffer, page_id);
        buffer.push(b'\t');
        copy_optional_field(buffer, parent_id);
        buffer.push(b'\t');
        buffer.extend_from_slice(position.to_string().as_bytes());
        buffer.push(b'\t');
        let unchanged = baseline
            .get(block.id.as_str())
            .is_some_and(|previous| block.same_stored_payload(previous));
        if unchanged {
            // The server keeps the existing row JSON for NULL staged values.
            buffer.extend_from_slice(b"\\N");
        } else {
            json.clear();
            serialize_stored_block(block, json)?;
            copy_json_bytes(buffer, json);
        }
        buffer.push(b'\n');
        if buffer.len() >= COPY_CHUNK_BYTES {
            flush_copy_buffer(writer, buffer)?;
        }
        copy_desired_blocks_tree(
            writer,
            buffer,
            json,
            baseline,
            page_id,
            Some(block.id.as_str()),
            &block.children,
        )?;
    }
    Ok(())
}

/// Stage desired pages and blocks in transaction-local tables through COPY,
/// then let PostgreSQL diff/upsert/delete rows. Existing payloads never cross
/// the client connection on a full snapshot write, unchanged copy-on-write
/// blocks are staged with NULL JSON so PostgreSQL reuses their existing bytes
/// (spec 560), and initial seeds insert in bulk instead of issuing one
/// statement per block.
fn stage_desired_rows(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
    baseline: Option<&Workspace>,
) -> io::Result<()> {
    transaction
        .batch_execute(
            "DROP TABLE IF EXISTS pg_temp.desired_pages;
             DROP TABLE IF EXISTS pg_temp.desired_blocks;
             CREATE TEMP TABLE desired_pages (
                 id TEXT PRIMARY KEY,
                 position BIGINT NOT NULL,
                 json TEXT NOT NULL
             ) ON COMMIT DROP;
             CREATE TEMP TABLE desired_blocks (
                 id TEXT PRIMARY KEY,
                 page_id TEXT NOT NULL,
                 parent_id TEXT,
                 position BIGINT NOT NULL,
                 json TEXT
             ) ON COMMIT DROP;",
        )
        .map_err(io::Error::other)?;

    let mut pages = transaction
        .copy_in("COPY desired_pages (id, position, json) FROM STDIN")
        .map_err(io::Error::other)?;
    let mut buffer = Vec::with_capacity(COPY_CHUNK_BYTES);
    for (position, page) in workspace.pages.iter().enumerate() {
        let json = stored_page_json(page)?;
        copy_field(&mut buffer, &page.id);
        buffer.push(b'\t');
        buffer.extend_from_slice((position as i64).to_string().as_bytes());
        buffer.push(b'\t');
        copy_field(&mut buffer, &json);
        buffer.push(b'\n');
        if buffer.len() >= COPY_CHUNK_BYTES {
            flush_copy_buffer(&mut pages, &mut buffer)?;
        }
    }
    flush_copy_buffer(&mut pages, &mut buffer)?;
    pages.finish().map_err(io::Error::other)?;

    let mut baseline_blocks = HashMap::new();
    if let Some(baseline) = baseline {
        for page in &baseline.pages {
            collect_baseline_blocks(&page.blocks, &mut baseline_blocks);
        }
    }
    let mut blocks = transaction
        .copy_in("COPY desired_blocks (id, page_id, parent_id, position, json) FROM STDIN")
        .map_err(io::Error::other)?;
    let mut block_json = Vec::with_capacity(1024);
    for page in &workspace.pages {
        copy_desired_blocks_tree(
            &mut blocks,
            &mut buffer,
            &mut block_json,
            &baseline_blocks,
            &page.id,
            None,
            &page.blocks,
        )?;
    }
    flush_copy_buffer(&mut blocks, &mut buffer)?;
    blocks.finish().map_err(io::Error::other)?;
    Ok(())
}

/// Write only changed rows. Explicit workspace replacement, imports and
/// ordinary mutations all use this path, so unchanged pages/blocks are not
/// deleted and reinserted.
pub(super) fn write_all_pages(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
) -> io::Result<()> {
    write_all_pages_with_baseline(transaction, workspace, None)
}

/// Full-snapshot write that may reuse existing JSON for copy-on-write blocks
/// shared with `baseline` (spec 560).
pub(super) fn write_all_pages_with_baseline(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
    baseline: Option<&Workspace>,
) -> io::Result<()> {
    stage_desired_rows(transaction, workspace, baseline)?;
    let updated_at = now_iso();
    transaction
        .execute(
            "INSERT INTO workspace_pages (id, position, json, updated_at)
             SELECT d.id, d.position, d.json, $1
             FROM desired_pages d
             WHERE NOT EXISTS (
                 SELECT 1 FROM workspace_pages w
                 WHERE w.id = d.id
                   AND w.position IS NOT DISTINCT FROM d.position
                   AND w.json IS NOT DISTINCT FROM d.json
             )
             ON CONFLICT (id) DO UPDATE SET
                 position = EXCLUDED.position,
                 json = EXCLUDED.json,
                 updated_at = EXCLUDED.updated_at",
            &[&updated_at],
        )
        .map_err(io::Error::other)?;
    transaction
        .execute(
            "INSERT INTO workspace_blocks (id, page_id, parent_id, position, json, updated_at)
             SELECT d.id, d.page_id, d.parent_id, d.position,
                    COALESCE(d.json, w.json), $1
             FROM desired_blocks d
             LEFT JOIN workspace_blocks w ON w.id = d.id
             WHERE NOT EXISTS (
                 SELECT 1 FROM workspace_blocks e
                 WHERE e.id = d.id
                   AND e.page_id IS NOT DISTINCT FROM d.page_id
                   AND e.parent_id IS NOT DISTINCT FROM d.parent_id
                   AND e.position IS NOT DISTINCT FROM d.position
                   AND e.json IS NOT DISTINCT FROM COALESCE(d.json, e.json)
             )
             ON CONFLICT (id) DO UPDATE SET
                 page_id = EXCLUDED.page_id,
                 parent_id = EXCLUDED.parent_id,
                 position = EXCLUDED.position,
                 json = EXCLUDED.json,
                 updated_at = EXCLUDED.updated_at",
            &[&updated_at],
        )
        .map_err(io::Error::other)?;
    transaction
        .execute(
            "DELETE FROM workspace_pages w
             WHERE NOT EXISTS (SELECT 1 FROM desired_pages d WHERE d.id = w.id)",
            &[],
        )
        .map_err(io::Error::other)?;
    transaction
        .execute(
            "DELETE FROM workspace_blocks w
             WHERE NOT EXISTS (SELECT 1 FROM desired_blocks d WHERE d.id = w.id)",
            &[],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

fn upsert_block_rows(
    transaction: &mut Transaction<'_>,
    rows: &[BlockRow],
    updated_at: &str,
) -> io::Result<()> {
    for chunk in rows.chunks(BLOCK_UPSERT_BATCH_ROWS) {
        let mut sql = String::from(
            "INSERT INTO workspace_blocks (id, page_id, parent_id, position, json, updated_at) VALUES ",
        );
        let mut params: Vec<&(dyn postgres::types::ToSql + Sync)> =
            Vec::with_capacity(chunk.len() * 6);
        for (index, row) in chunk.iter().enumerate() {
            if index > 0 {
                sql.push(',');
            }
            let base = index * 6;
            sql.push_str(&format!(
                "(${}, ${}, ${}, ${}, ${}, ${})",
                base + 1,
                base + 2,
                base + 3,
                base + 4,
                base + 5,
                base + 6
            ));
            params.push(&row.id);
            params.push(&row.page_id);
            params.push(&row.parent_id);
            params.push(&row.position);
            params.push(&row.json);
            params.push(&updated_at);
        }
        sql.push_str(
            " ON CONFLICT (id) DO UPDATE SET
                 page_id = EXCLUDED.page_id,
                 parent_id = EXCLUDED.parent_id,
                 position = EXCLUDED.position,
                 json = EXCLUDED.json,
                 updated_at = EXCLUDED.updated_at",
        );
        transaction
            .execute(sql.as_str(), params.as_slice())
            .map_err(io::Error::other)?;
    }
    Ok(())
}

/// Upsert one pre-serialized block row (without child payload).
fn upsert_block_row(
    transaction: &mut Transaction<'_>,
    id: &str,
    page_id: &str,
    parent_id: Option<&str>,
    position: i64,
    json: &str,
) -> io::Result<()> {
    transaction
        .execute(
            "INSERT INTO workspace_blocks (id, page_id, parent_id, position, json, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO UPDATE SET
                 page_id = EXCLUDED.page_id,
                 parent_id = EXCLUDED.parent_id,
                 position = EXCLUDED.position,
                 json = EXCLUDED.json,
                 updated_at = EXCLUDED.updated_at",
            &[&id, &page_id, &parent_id, &position, &json, &now_iso()],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

struct RepositionedBlock {
    id: String,
    page_id: String,
    parent_id: Option<String>,
    position: i64,
}

#[allow(clippy::too_many_arguments)]
fn collect_scoped_blocks(
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
    baseline: &HashMap<&str, &Block>,
    existing: &mut HashMap<String, (Option<String>, i64, String)>,
    upserts: &mut Vec<BlockRow>,
    moved: &mut Vec<RepositionedBlock>,
) -> io::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        let parent = parent_id.map(str::to_string);
        let position = position as i64;
        let baseline_matches = baseline
            .get(block.id.as_str())
            .is_some_and(|previous| block.same_stored_payload(previous));
        match existing.remove(&block.id) {
            Some((old_parent, old_position, old_json)) => {
                let same_slot = old_parent == parent && old_position == position;
                if baseline_matches {
                    if !same_slot {
                        moved.push(RepositionedBlock {
                            id: block.id.clone(),
                            page_id: page_id.to_string(),
                            parent_id: parent,
                            position,
                        });
                    }
                } else {
                    let json = stored_block_json(block)?;
                    if !same_slot || old_json != json {
                        upserts.push(BlockRow {
                            id: block.id.clone(),
                            page_id: page_id.to_string(),
                            parent_id: parent,
                            position,
                            json,
                        });
                    }
                }
            }
            None => {
                // A baseline-matching block whose row is absent from this page
                // (for example a block moved between pages) must still be
                // inserted with serialized JSON once.
                let json = stored_block_json(block)?;
                upserts.push(BlockRow {
                    id: block.id.clone(),
                    page_id: page_id.to_string(),
                    parent_id: parent,
                    position,
                    json,
                });
            }
        }
        collect_scoped_blocks(
            page_id,
            Some(block.id.as_str()),
            &block.children,
            baseline,
            existing,
            upserts,
            moved,
        )?;
    }
    Ok(())
}

fn update_block_location(
    transaction: &mut Transaction<'_>,
    block: &RepositionedBlock,
    updated_at: &str,
) -> io::Result<()> {
    transaction
        .execute(
            "UPDATE workspace_blocks
             SET page_id = $1, parent_id = $2, position = $3, updated_at = $4
             WHERE id = $5",
            &[
                &block.page_id,
                &block.parent_id,
                &block.position,
                &updated_at,
                &block.id,
            ],
        )
        .map_err(io::Error::other)?;
    Ok(())
}

/// Write one page and its block tree, reading and updating only that page's
/// rows. Ordinary page edits use this path (spec 496) instead of scanning and
/// serializing the entire workspace; blocks matching the persisted baseline
/// reuse their row JSON while only genuinely changed or new blocks serialize
/// (spec 564).
pub(super) fn write_page_scoped(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
    page_id: &str,
    baseline: Option<&Workspace>,
) -> io::Result<()> {
    let Some(index) = workspace.pages.iter().position(|page| page.id == page_id) else {
        transaction
            .execute(
                "DELETE FROM workspace_blocks WHERE page_id = $1",
                &[&page_id],
            )
            .map_err(io::Error::other)?;
        transaction
            .execute("DELETE FROM workspace_pages WHERE id = $1", &[&page_id])
            .map_err(io::Error::other)?;
        return Ok(());
    };
    let page = &workspace.pages[index];
    let desired_page = stored_page_json(page)?;
    let existing_page = transaction
        .query_opt(
            "SELECT position, json FROM workspace_pages WHERE id = $1",
            &[&page_id],
        )
        .map_err(io::Error::other)?;
    let page_unchanged = existing_page.is_some_and(|row| {
        row.get::<_, i64>(0) == index as i64 && row.get::<_, String>(1) == desired_page
    });
    if !page_unchanged {
        write_page(transaction, page, index)?;
    }

    let mut existing: HashMap<String, (Option<String>, i64, String)> = transaction
        .query(
            "SELECT id, parent_id, position, json FROM workspace_blocks WHERE page_id = $1",
            &[&page_id],
        )
        .map_err(io::Error::other)?
        .into_iter()
        .map(|row| {
            (
                row.get::<_, String>(0),
                (
                    row.get::<_, Option<String>>(1),
                    row.get::<_, i64>(2),
                    row.get::<_, String>(3),
                ),
            )
        })
        .collect();
    let mut baseline_blocks = HashMap::new();
    if let Some(baseline) = baseline {
        for page in &baseline.pages {
            collect_baseline_blocks(&page.blocks, &mut baseline_blocks);
        }
    }
    let mut upserts = Vec::new();
    let mut moved = Vec::new();
    collect_scoped_blocks(
        page_id,
        None,
        &page.blocks,
        &baseline_blocks,
        &mut existing,
        &mut upserts,
        &mut moved,
    )?;
    let now = now_iso();
    upsert_block_rows(transaction, &upserts, &now)?;
    for block in &moved {
        update_block_location(transaction, block, &now)?;
    }
    for (id, _) in existing {
        transaction
            .execute("DELETE FROM workspace_blocks WHERE id = $1", &[&id])
            .map_err(io::Error::other)?;
    }
    Ok(())
}

/// Write only the owning page (when changed) and one block row or subtree.
pub(super) fn write_block_scoped(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
    page_id: &str,
    block_id: &str,
    baseline: Option<&Workspace>,
) -> io::Result<()> {
    let Some(index) = workspace.pages.iter().position(|page| page.id == page_id) else {
        transaction
            .execute("DELETE FROM workspace_blocks WHERE id = $1", &[&block_id])
            .map_err(io::Error::other)?;
        return Ok(());
    };
    let page = &workspace.pages[index];
    let desired_page = stored_page_json(page)?;
    let existing_page = transaction
        .query_opt(
            "SELECT position, json FROM workspace_pages WHERE id = $1",
            &[&page_id],
        )
        .map_err(io::Error::other)?;
    let page_unchanged = existing_page.is_some_and(|row| {
        row.get::<_, i64>(0) == index as i64 && row.get::<_, String>(1) == desired_page
    });
    if !page_unchanged {
        write_page(transaction, page, index)?;
    }
    let Some((parent_id, position, block)) = find_block_slot(&page.blocks, block_id, None) else {
        delete_block_subtree(transaction, page_id, block_id)?;
        return Ok(());
    };
    let baseline_matches = baseline
        .and_then(|baseline| {
            let page = baseline.pages.iter().find(|page| page.id == page_id)?;
            find_block_slot(&page.blocks, block_id, None)
        })
        .is_some_and(|(_, _, previous)| block.same_stored_payload(previous));
    let existing = transaction
        .query_opt(
            "SELECT page_id, parent_id, position, json
             FROM workspace_blocks WHERE id = $1",
            &[&block_id],
        )
        .map_err(io::Error::other)?;
    if let Some(row) = existing {
        let same_slot = row.get::<_, String>(0) == page_id
            && row.get::<_, Option<String>>(1) == parent_id
            && row.get::<_, i64>(2) == position as i64;
        if baseline_matches {
            if !same_slot {
                update_block_location(
                    transaction,
                    &RepositionedBlock {
                        id: block_id.to_string(),
                        page_id: page_id.to_string(),
                        parent_id,
                        position: position as i64,
                    },
                    &now_iso(),
                )?;
            }
            return Ok(());
        }
        let json = stored_block_json(block)?;
        if same_slot && row.get::<_, String>(3) == json {
            return Ok(());
        }
        upsert_block_row(
            transaction,
            block_id,
            page_id,
            parent_id.as_deref(),
            position as i64,
            &json,
        )?;
        return Ok(());
    }
    let json = stored_block_json(block)?;
    upsert_block_row(
        transaction,
        block_id,
        page_id,
        parent_id.as_deref(),
        position as i64,
        &json,
    )
}

pub(super) fn refresh_positions(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
) -> io::Result<()> {
    for (position, page) in workspace.pages.iter().enumerate() {
        transaction
            .execute(
                "UPDATE workspace_pages SET position = $1 WHERE id = $2",
                &[&(position as i64), &page.id],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}

fn collect_block_rows(
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
    out: &mut Vec<BlockRow>,
) -> io::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        out.push(BlockRow {
            id: block.id.clone(),
            page_id: page_id.to_string(),
            parent_id: parent_id.map(str::to_string),
            position: position as i64,
            json: stored_block_json(block)?,
        });
        collect_block_rows(page_id, Some(block.id.as_str()), &block.children, out)?;
    }
    Ok(())
}

pub(super) fn write_blocks_recursive(
    transaction: &mut Transaction<'_>,
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
) -> io::Result<()> {
    let mut rows = Vec::new();
    collect_block_rows(page_id, parent_id, blocks, &mut rows)?;
    upsert_block_rows(transaction, &rows, &now_iso())
}

pub(super) fn write_block_row(
    transaction: &mut Transaction<'_>,
    page_id: &str,
    parent_id: Option<&str>,
    position: usize,
    block: &Block,
) -> io::Result<()> {
    let row = BlockRow {
        id: block.id.clone(),
        page_id: page_id.to_string(),
        parent_id: parent_id.map(str::to_string),
        position: position as i64,
        json: stored_block_json(block)?,
    };
    upsert_block_rows(transaction, &[row], &now_iso())
}

/// Read workspace metadata only, with an empty page list (spec 559).
pub(super) fn read_workspace_head<C: postgres::GenericClient>(
    client: &mut C,
) -> io::Result<Option<Workspace>> {
    let row = client
        .query_opt("SELECT json FROM workspace_meta WHERE id = 1", &[])
        .map_err(io::Error::other)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let meta_json: String = row.get(0);
    let meta: WorkspaceMeta = serde_json::from_str(&meta_json)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(Some(meta.into_workspace(Vec::new())))
}

/// Read ordered page ids and per-page content/block markers (spec 559).
pub(super) fn read_page_markers<C: postgres::GenericClient>(
    client: &mut C,
) -> io::Result<Vec<(String, String)>> {
    let rows = client
        .query(
            "SELECT p.id,
                    md5(p.json) || ':' || p.position::text || ':' ||
                    COALESCE((
                        SELECT count(*)::text || ':' ||
                            COALESCE(md5(string_agg(
                                b.id || ':' || COALESCE(b.parent_id, '') || ':' ||
                                    b.position::text || ':' || md5(b.json),
                                ',' ORDER BY b.id
                            )), '')
                        FROM workspace_blocks b
                        WHERE b.page_id = p.id
                    ), '0:')
             FROM workspace_pages p
             ORDER BY p.position, p.id",
            &[],
        )
        .map_err(io::Error::other)?;
    Ok(rows
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect())
}

/// Read only the requested pages and their block trees (spec 559).
pub(super) fn read_pages_with_blocks<C: postgres::GenericClient>(
    client: &mut C,
    ids: &[String],
) -> io::Result<Vec<Page>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids = ids.to_vec();
    let page_rows = client
        .query(
            "SELECT json FROM workspace_pages
             WHERE id = ANY($1)
             ORDER BY position, id",
            &[&ids],
        )
        .map_err(io::Error::other)?;
    let mut pages: Vec<Page> = page_rows
        .into_iter()
        .map(|row| {
            let json: String = row.get(0);
            serde_json::from_str(&json)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
        })
        .collect::<io::Result<_>>()?;
    let block_rows = client
        .query(
            "SELECT page_id, parent_id, position, json FROM workspace_blocks
             WHERE page_id = ANY($1)
             ORDER BY page_id, position, id",
            &[&ids],
        )
        .map_err(io::Error::other)?;
    let mut by_page: HashMap<String, Vec<StoredBlock>> = HashMap::new();
    for row in block_rows {
        let page_id: String = row.get(0);
        let parent_id: Option<String> = row.get(1);
        let position: i64 = row.get(2);
        let json: String = row.get(3);
        let block: Block = serde_json::from_str(&json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        by_page.entry(page_id).or_default().push(StoredBlock {
            parent_id,
            position,
            block,
        });
    }
    for page in &mut pages {
        attach_blocks(page, by_page.remove(&page.id).unwrap_or_default());
    }
    Ok(pages)
}

pub(super) fn read_workspace<C: postgres::GenericClient>(
    client: &mut C,
) -> io::Result<Option<Workspace>> {
    let row = client
        .query_opt("SELECT json FROM workspace_meta WHERE id = 1", &[])
        .map_err(io::Error::other)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let meta_json: String = row.get(0);
    let meta: WorkspaceMeta = serde_json::from_str(&meta_json)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let mut pages = read_pages(client)?;
    let mut blocks = read_blocks(client)?;
    for page in &mut pages {
        attach_blocks(page, blocks.remove(&page.id).unwrap_or_default());
    }
    Ok(Some(meta.into_workspace(pages)))
}

fn read_pages<C: postgres::GenericClient>(client: &mut C) -> io::Result<Vec<Page>> {
    let rows = client
        .query(
            "SELECT json FROM workspace_pages ORDER BY position, id",
            &[],
        )
        .map_err(io::Error::other)?;
    rows.into_iter()
        .map(|row| {
            let json: String = row.get(0);
            serde_json::from_str(&json)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
        })
        .collect()
}

struct StoredBlock {
    parent_id: Option<String>,
    position: i64,
    block: Block,
}

fn read_blocks<C: postgres::GenericClient>(
    client: &mut C,
) -> io::Result<HashMap<String, Vec<StoredBlock>>> {
    let rows = client
        .query(
            "SELECT page_id, parent_id, position, json FROM workspace_blocks
             ORDER BY page_id, position, id",
            &[],
        )
        .map_err(io::Error::other)?;
    let mut by_page: HashMap<String, Vec<StoredBlock>> = HashMap::new();
    for row in rows {
        let page_id: String = row.get(0);
        let parent_id: Option<String> = row.get(1);
        let position: i64 = row.get(2);
        let json: String = row.get(3);
        let block: Block = serde_json::from_str(&json)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        by_page.entry(page_id).or_default().push(StoredBlock {
            parent_id,
            position,
            block,
        });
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
    page.blocks = build_level(None, &mut children, &mut visited);
}

fn build_level(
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
            block.children = build_level(Some(&block.id), children, visited);
            Some(block)
        })
        .collect()
}

pub(super) fn find_block_slot<'a>(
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

pub(super) fn delete_block_subtree(
    transaction: &mut Transaction<'_>,
    page_id: &str,
    block_id: &str,
) -> io::Result<()> {
    let mut stack = vec![block_id.to_string()];
    while let Some(id) = stack.pop() {
        let rows = transaction
            .query(
                "SELECT id FROM workspace_blocks WHERE page_id = $1 AND parent_id = $2",
                &[&page_id, &id],
            )
            .map_err(io::Error::other)?;
        stack.extend(rows.into_iter().map(|row| row.get::<_, String>(0)));
        transaction
            .execute(
                "DELETE FROM workspace_blocks WHERE page_id = $1 AND id = $2",
                &[&page_id, &id],
            )
            .map_err(io::Error::other)?;
    }
    Ok(())
}
