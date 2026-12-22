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
        Workspace::from_stored_parts(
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
        )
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

fn stored_block_json(block: &Block) -> io::Result<String> {
    let mut stored = block.clone();
    stored.children.clear();
    serde_json::to_string(&stored).map_err(io::Error::other)
}

fn collect_desired_blocks(
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
    out: &mut Vec<(String, String, Option<String>, i64, String)>,
) -> io::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        out.push((
            block.id.clone(),
            page_id.to_string(),
            parent_id.map(str::to_string),
            position as i64,
            stored_block_json(block)?,
        ));
        collect_desired_blocks(page_id, Some(block.id.as_str()), &block.children, out)?;
    }
    Ok(())
}

/// Write only changed rows. Explicit workspace replacement, imports and
/// ordinary mutations all use this path, so unchanged pages/blocks are not
/// deleted and reinserted.
pub(super) fn write_all_pages(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
) -> io::Result<()> {
    let existing_pages: HashMap<String, (i64, String)> = transaction
        .query("SELECT id, position, json FROM workspace_pages", &[])
        .map_err(io::Error::other)?
        .into_iter()
        .map(|row| {
            (
                row.get::<_, String>(0),
                (row.get::<_, i64>(1), row.get::<_, String>(2)),
            )
        })
        .collect();
    let mut existing_pages = existing_pages;
    let existing_blocks: HashMap<String, (String, Option<String>, i64, String)> = transaction
        .query(
            "SELECT id, page_id, parent_id, position, json FROM workspace_blocks",
            &[],
        )
        .map_err(io::Error::other)?
        .into_iter()
        .map(|row| {
            (
                row.get::<_, String>(0),
                (
                    row.get::<_, String>(1),
                    row.get::<_, Option<String>>(2),
                    row.get::<_, i64>(3),
                    row.get::<_, String>(4),
                ),
            )
        })
        .collect();
    let mut existing_blocks = existing_blocks;

    let mut desired_pages = Vec::with_capacity(workspace.pages.len());
    let mut desired_blocks = Vec::new();
    for (position, page) in workspace.pages.iter().enumerate() {
        desired_pages.push((page.id.clone(), position as i64, stored_page_json(page)?));
        collect_desired_blocks(&page.id, None, &page.blocks, &mut desired_blocks)?;
    }

    for (index, (id, position, json)) in desired_pages.iter().enumerate() {
        let unchanged = existing_pages
            .remove(id)
            .is_some_and(|(old_position, old_json)| {
                old_position == *position && old_json == json.as_str()
            });
        if !unchanged {
            write_page(transaction, &workspace.pages[index], index)?;
        }
    }
    for (id, page_id, parent_id, position, json) in desired_blocks {
        let unchanged = existing_blocks.remove(&id).is_some_and(
            |(old_page, old_parent, old_position, old_json)| {
                old_page == page_id
                    && old_parent == parent_id
                    && old_position == position
                    && old_json == json.as_str()
            },
        );
        if !unchanged {
            upsert_block_row(
                transaction,
                &id,
                &page_id,
                parent_id.as_deref(),
                position,
                &json,
            )?;
        }
    }
    for (id, _) in existing_pages {
        transaction
            .execute("DELETE FROM workspace_pages WHERE id = $1", &[&id])
            .map_err(io::Error::other)?;
    }
    for (id, _) in existing_blocks {
        transaction
            .execute("DELETE FROM workspace_blocks WHERE id = $1", &[&id])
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

/// Write one page and its block tree, reading and updating only that page's
/// rows. Ordinary page edits use this path (spec 496) instead of scanning and
/// serializing the entire workspace.
pub(super) fn write_page_scoped(
    transaction: &mut Transaction<'_>,
    workspace: &Workspace,
    page_id: &str,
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

    let mut desired = Vec::new();
    collect_desired_blocks(page_id, None, &page.blocks, &mut desired)?;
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
    for (id, page_id, parent_id, position, json) in desired {
        let unchanged = existing
            .remove(&id)
            .is_some_and(|(old_parent, old_position, old_json)| {
                old_parent == parent_id && old_position == position && old_json == json
            });
        if !unchanged {
            upsert_block_row(
                transaction,
                &id,
                &page_id,
                parent_id.as_deref(),
                position,
                &json,
            )?;
        }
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
    let json = stored_block_json(block)?;
    let existing = transaction
        .query_opt(
            "SELECT page_id, parent_id, position, json
             FROM workspace_blocks WHERE id = $1",
            &[&block_id],
        )
        .map_err(io::Error::other)?;
    let unchanged = existing.is_some_and(|row| {
        row.get::<_, String>(0) == page_id
            && row.get::<_, Option<String>>(1) == parent_id
            && row.get::<_, i64>(2) == position as i64
            && row.get::<_, String>(3) == json
    });
    if !unchanged {
        upsert_block_row(
            transaction,
            block_id,
            page_id,
            parent_id.as_deref(),
            position as i64,
            &json,
        )?;
    }
    Ok(())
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

pub(super) fn write_blocks_recursive(
    transaction: &mut Transaction<'_>,
    page_id: &str,
    parent_id: Option<&str>,
    blocks: &[Block],
) -> io::Result<()> {
    for (position, block) in blocks.iter().enumerate() {
        write_block_row(transaction, page_id, parent_id, position, block)?;
        write_blocks_recursive(
            transaction,
            page_id,
            Some(block.id.as_str()),
            &block.children,
        )?;
    }
    Ok(())
}

pub(super) fn write_block_row(
    transaction: &mut Transaction<'_>,
    page_id: &str,
    parent_id: Option<&str>,
    position: usize,
    block: &Block,
) -> io::Result<()> {
    let mut stored = block.clone();
    stored.children.clear();
    let json = serde_json::to_string(&stored).map_err(io::Error::other)?;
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
            &[
                &block.id,
                &page_id,
                &parent_id,
                &(position as i64),
                &json,
                &now_iso(),
            ],
        )
        .map_err(io::Error::other)?;
    Ok(())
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
