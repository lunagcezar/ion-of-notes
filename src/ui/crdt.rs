//! Client-side Yrs session for the current page (spec-043).
//!
//! The editor still owns `Block.text`; this session derives a minimal diff from
//! the last known text, applies it to a Yrs document, and returns a compact
//! update for the server. Remote updates are applied back and projected into
//! the page.

use crate::model::{Block, Page, PageProperty, TextEdit, Workspace};
use std::collections::{BTreeMap, HashSet};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Doc, GetString, ReadTxn, Text, TextRef, Transact, Update};

/// One collaboration/awareness session identifier format for the desktop.
pub(super) fn new_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub(super) fn new_session_uuid(session: &str) -> uuid::Uuid {
    uuid::Uuid::parse_str(session).unwrap_or_else(|_| {
        tracing::warn!(session, "unexpected desktop collaboration session format");
        uuid::Uuid::new_v4()
    })
}

/// One local text edit rebased onto a checkpoint generation reset.
#[derive(Debug, Clone)]
pub struct CrdtRebasedEdit {
    pub block_id: String,
    pub text: String,
    pub update: Vec<u8>,
}

/// One local/remote divergence that could not be merged automatically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrdtConflict {
    /// `title`, `block:<id>` or `property:<key>`.
    pub target: String,
    pub base: String,
    pub local: String,
    pub remote: String,
    pub resolution: String,
}

/// Result of rebasing local offline edits across a generation reset.
#[derive(Debug, Clone)]
pub struct CrdtResetRebase {
    pub server_page: Page,
    pub page: Page,
    pub edits: Vec<CrdtRebasedEdit>,
    /// Additional document update for merged title/properties/structure.
    pub other_update: Option<Vec<u8>>,
    /// Divergences preserved with an explicit resolution and source copies.
    pub conflicts: Vec<CrdtConflict>,
}

#[derive(Default)]
pub struct CrdtSession {
    doc: Doc,
    page_id: Option<String>,
    generation: u64,
    last_text: BTreeMap<String, String>,
    last_chars: BTreeMap<String, usize>,
    structure_ids: HashSet<String>,
}

impl CrdtSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start an empty document and wait for the server's full update. Use this
    /// when the page already has a server-side CRDT document, so both sides do
    /// not insert the same initial text independently.
    pub fn open_empty(&mut self, page_id: &str) {
        self.doc = Doc::new();
        self.page_id = Some(page_id.to_string());
        self.generation = 0;
        self.last_text.clear();
        self.last_chars.clear();
        self.structure_ids.clear();
    }

    /// Checkpoint generation last observed for this page.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Record the server checkpoint generation after a sync/reset.
    pub fn set_generation(&mut self, generation: u64) {
        self.generation = generation;
    }

    /// Refresh the local diff baseline from the merged document.
    pub fn baseline_page(&mut self, page: &Page) {
        self.last_text.clear();
        self.last_chars.clear();
        self.track_structure(page);
        let mut texts = BTreeMap::new();
        crate::crdt_text::collect_block_texts(&self.doc, &page.blocks, &mut texts);
        let txn = self.doc.transact();
        for (block_id, text) in texts {
            let value = text.get_string(&txn);
            self.last_chars
                .insert(block_id.clone(), value.chars().count());
            self.last_text.insert(block_id, value);
        }
    }

    /// Start a fresh document from the current page snapshot.
    pub fn open_page(&mut self, page: &Page) {
        self.open_page_with_workspace(page, &Workspace::new(""));
    }

    /// Start a fresh document from the page and its data-source rows.
    pub fn open_page_with_workspace(&mut self, page: &Page, workspace: &Workspace) {
        self.doc = Doc::new();
        self.page_id = Some(page.id.clone());
        self.generation = 0;
        self.last_text.clear();
        self.last_chars.clear();
        let title = self.doc.get_or_insert_text("title");
        let texts = crate::crdt_text::collect_text_snapshots(&self.doc, &page.blocks);
        {
            let mut txn = self.doc.transact_mut();
            title.insert(&mut txn, 0, &page.title);
            for (block_id, text, value) in texts {
                if !value.is_empty() {
                    text.insert(&mut txn, 0, &value);
                }
                self.last_chars
                    .insert(block_id.clone(), value.chars().count());
                self.last_text.insert(block_id, value);
            }
        }
        let _ = crate::server::crdt::seed_page_objects(&self.doc, page, workspace);
        self.track_structure(page);
    }

    fn track_structure(&mut self, page: &Page) {
        self.structure_ids.clear();
        collect_block_ids(&page.blocks, &mut self.structure_ids);
    }

    /// Insert structure entries for blocks created after the document opened.
    /// This keeps a split block visible before the next full structure commit.
    pub fn sync_new_blocks(&mut self, page: &Page) {
        let mut missing = Vec::new();
        collect_missing_blocks(&page.blocks, None, &self.structure_ids, &mut missing);
        for (parent, position, block) in missing {
            if crate::server::crdt::set_structure(&self.doc, block, parent.as_deref(), position)
                .is_ok()
            {
                self.structure_ids.insert(block.id.clone());
            }
        }
    }

    pub fn page_id(&self) -> Option<&str> {
        self.page_id.as_deref()
    }

    pub fn state_vector(&self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    /// Encode the whole document, used to seed a peer before incremental
    /// updates (spec-141).
    pub fn full_update(&self) -> Vec<u8> {
        let txn = self.doc.transact();
        txn.encode_diff_v1(&yrs::StateVector::default())
    }

    /// Apply a remote update and refresh the local diff baseline.
    pub fn apply_update(&mut self, update: &[u8]) -> Result<(), String> {
        let decoded = Update::decode_v1(update).map_err(|error| error.to_string())?;
        {
            let mut txn = self.doc.transact_mut();
            txn.apply_update(decoded)
                .map_err(|error| error.to_string())?;
        }
        self.refresh_last_text();
        Ok(())
    }

    /// Apply one local text edit and return an update when the text changed.
    pub fn local_text(
        &mut self,
        block_id: &str,
        new_text: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let Some(edit) = self.track_text(block_id, new_text) else {
            return Ok(None);
        };
        self.apply_text_edit(block_id, &edit).map(Some)
    }

    /// Compute and remember one local text edit without touching the CRDT
    /// document. The caller can rebase comment anchors and then decide whether
    /// a remote target needs the Yrs update (spec-182, spec-183).
    pub fn track_text(&mut self, block_id: &str, new_text: &str) -> Option<TextEdit> {
        let old_text = match self.last_text.get(block_id) {
            Some(old) => old.clone(),
            None => {
                let text = self.doc.get_or_insert_text(format!("block:{block_id}"));
                let txn = self.doc.transact();
                let current = text.get_string(&txn);
                self.last_text.insert(block_id.to_string(), current.clone());
                self.last_chars
                    .insert(block_id.to_string(), current.chars().count());
                current
            }
        };
        let edit = TextEdit::between(&old_text, new_text)?;
        self.last_text
            .insert(block_id.to_string(), new_text.to_string());
        self.last_chars
            .insert(block_id.to_string(), new_text.chars().count());
        Some(edit)
    }

    /// Apply an already computed edit to the Yrs document.
    ///
    /// `TextEdit` uses character offsets for comments and the editor, while
    /// Yrs text operations use UTF-8 byte offsets by default (spec-444).
    pub fn apply_text_edit(&mut self, block_id: &str, edit: &TextEdit) -> Result<Vec<u8>, String> {
        let text = self.doc.get_or_insert_text(format!("block:{block_id}"));
        let current = {
            let txn = self.doc.transact();
            text.get_string(&txn)
        };
        let start = byte_index_for_char(&current, edit.at);
        let end = byte_index_for_char(&current, edit.at.saturating_add(edit.delete));
        let mut txn = self.doc.transact_mut();
        if end > start {
            text.remove_range(&mut txn, start as u32, (end - start) as u32);
        }
        if !edit.insert.is_empty() {
            text.insert(&mut txn, start as u32, &edit.insert);
        }
        Ok(txn.encode_update_v1())
    }

    /// Rebuild from a checkpoint reset while preserving local offline edits
    /// made against the retired generation (specs 566, 584). Non-overlapping
    /// text edits merge in three ways; overlapping text, structural or property
    /// conflicts keep the local choice and record the remote copy explicitly.
    pub fn rebase_after_reset(
        &mut self,
        server_update: &[u8],
        generation: u64,
        base_page: &Page,
        local_page: &Page,
    ) -> Result<CrdtResetRebase, String> {
        let new_doc = Doc::new();
        {
            let decoded = Update::decode_v1(server_update).map_err(|error| error.to_string())?;
            let mut txn = new_doc.transact_mut();
            txn.apply_update(decoded)
                .map_err(|error| error.to_string())?;
        }
        self.doc = new_doc;
        self.page_id = Some(local_page.id.clone());
        self.generation = generation;
        self.last_text.clear();
        self.last_chars.clear();
        self.structure_ids.clear();

        let mut server_page = local_page.clone();
        self.project_page(&mut server_page)?;
        let server_texts = flatten_block_texts(&server_page.blocks);
        let mut merged_page = server_page.clone();
        let mut conflicts = Vec::new();

        let (merged_title, title_conflict) =
            merge_text_three_way(&base_page.title, &local_page.title, &server_page.title);
        if title_conflict {
            conflicts.push(CrdtConflict {
                target: "title".to_string(),
                base: base_page.title.clone(),
                local: local_page.title.clone(),
                remote: server_page.title.clone(),
                resolution: "kept local title".to_string(),
            });
        }
        merged_page.title = merged_title;
        merged_page.blocks = merge_block_lists(
            &base_page.blocks,
            &server_page.blocks,
            &local_page.blocks,
            &mut conflicts,
        );
        merged_page.properties = merge_page_properties(
            &base_page.properties,
            &server_page.properties,
            &local_page.properties,
            &mut conflicts,
        );

        let merged_texts = flatten_block_texts(&merged_page.blocks);
        let mut edits = Vec::new();
        for (block_id, merged_text) in &merged_texts {
            let remote_text = server_texts.get(block_id).cloned().unwrap_or_default();
            if merged_text == &remote_text && server_texts.contains_key(block_id) {
                continue;
            }
            let before = self.doc.transact().state_vector();
            let text_ref = self.doc.get_or_insert_text(format!("block:{block_id}"));
            let current = text_ref.get_string(&self.doc.transact());
            if current != *merged_text {
                let mut txn = self.doc.transact_mut();
                if !current.is_empty() {
                    text_ref.remove_range(&mut txn, 0, current.len() as u32);
                }
                if !merged_text.is_empty() {
                    text_ref.insert(&mut txn, 0, merged_text);
                }
            }
            let update = self.doc.transact().encode_diff_v1(&before);
            if !update.is_empty() {
                edits.push(CrdtRebasedEdit {
                    block_id: block_id.clone(),
                    text: merged_text.clone(),
                    update,
                });
            }
        }

        let before_other = self.doc.transact().state_vector();
        if merged_page.title != server_page.title {
            let title = self.doc.get_or_insert_text("title");
            let current = title.get_string(&self.doc.transact());
            if current != merged_page.title {
                let mut txn = self.doc.transact_mut();
                if !current.is_empty() {
                    title.remove_range(&mut txn, 0, current.len() as u32);
                }
                if !merged_page.title.is_empty() {
                    title.insert(&mut txn, 0, &merged_page.title);
                }
            }
        }
        for (key, property) in &merged_page.properties {
            if server_page.properties.get(key) != Some(property) {
                crate::server::crdt::set_property(&self.doc, key, property)?;
            }
        }
        for key in server_page.properties.keys() {
            if !merged_page.properties.contains_key(key) {
                crate::server::crdt::remove_property(&self.doc, key);
            }
        }
        let server_structure = block_structure_map(&server_page.blocks);
        let merged_structure = block_structure_map(&merged_page.blocks);
        for (id, entry) in &merged_structure {
            if server_structure.get(id) != Some(entry) {
                let (parent, position, block) = entry;
                crate::server::crdt::set_structure(
                    &self.doc,
                    block,
                    parent.as_deref(),
                    *position,
                )?;
            }
        }
        for id in server_structure.keys() {
            if !merged_structure.contains_key(id) {
                crate::server::crdt::remove_structure(&self.doc, id);
            }
        }
        let other_update = {
            let update = self.doc.transact().encode_diff_v1(&before_other);
            (!update.is_empty()).then_some(update)
        };
        self.baseline_page(&merged_page);
        Ok(CrdtResetRebase {
            server_page,
            page: merged_page,
            edits,
            other_update,
            conflicts,
        })
    }

    /// Write the merged title/structure/properties/block text back into a page.
    pub fn project_page(&self, page: &mut Page) -> Result<(), String> {
        crate::server::crdt::project_page_objects(&self.doc, page)?;
        let title = self.doc.get_or_insert_text("title");
        let mut texts = BTreeMap::new();
        crate::crdt_text::collect_block_texts(&self.doc, &page.blocks, &mut texts);
        let txn = self.doc.transact();
        page.title = title.get_string(&txn);
        crate::crdt_text::project_blocks(&texts, &txn, &mut page.blocks);
        Ok(())
    }

    /// Write merged data-source rows for this page into the workspace.
    pub fn project_rows(&self, workspace: &mut Workspace) -> Result<(), String> {
        let page_id = self
            .page_id
            .as_deref()
            .ok_or_else(|| "no CRDT page is open".to_string())?;
        crate::server::crdt::project_page_rows(&self.doc, workspace, page_id)
    }

    /// Plan structure/property/row differences as one update.
    pub fn plan_page_changes(
        &self,
        old: &Page,
        new: &Page,
        old_workspace: &Workspace,
        new_workspace: &Workspace,
    ) -> Result<Option<Vec<u8>>, String> {
        crate::server::crdt::plan_page_changes(&self.doc, old, new, old_workspace, new_workspace)
    }

    fn refresh_last_text(&mut self) {
        let keys: Vec<String> = self.last_text.keys().cloned().collect();
        let refs: Vec<(String, TextRef)> = keys
            .iter()
            .map(|key| {
                (
                    key.clone(),
                    self.doc.get_or_insert_text(format!("block:{key}")),
                )
            })
            .collect();
        let txn = self.doc.transact();
        for (key, text) in refs {
            let value = text.get_string(&txn);
            self.last_chars.insert(key.clone(), value.chars().count());
            self.last_text.insert(key, value);
        }
    }
}

fn flatten_block_texts(blocks: &[Block]) -> BTreeMap<String, String> {
    let mut texts = BTreeMap::new();
    fn visit(blocks: &[Block], out: &mut BTreeMap<String, String>) {
        for block in blocks {
            out.insert(block.id.clone(), block.text.clone());
            visit(&block.children, out);
        }
    }
    visit(blocks, &mut texts);
    texts
}

fn byte_index_for_char(text: &str, char_index: usize) -> usize {
    if char_index == 0 {
        return 0;
    }
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

fn collect_block_ids(blocks: &[Block], out: &mut HashSet<String>) {
    for block in blocks {
        out.insert(block.id.clone());
        collect_block_ids(&block.children, out);
    }
}

fn collect_missing_blocks<'a>(
    blocks: &'a [Block],
    parent: Option<&'a str>,
    known: &HashSet<String>,
    out: &mut Vec<(Option<String>, u32, &'a Block)>,
) {
    for (position, block) in blocks.iter().enumerate() {
        if !known.contains(&block.id) {
            out.push((parent.map(str::to_string), position as u32, block));
        }
        collect_missing_blocks(&block.children, Some(&block.id), known, out);
    }
}

#[derive(Debug, Clone)]
struct CharEdit {
    start: usize,
    end: usize,
    insert: Vec<char>,
}

impl CharEdit {
    fn from_text_edit(edit: TextEdit) -> Self {
        Self {
            start: edit.at,
            end: edit.at + edit.delete,
            insert: edit.insert.chars().collect(),
        }
    }

    fn is_insert(&self) -> bool {
        self.start == self.end
    }
}

fn char_edit(base: &str, target: &str) -> Option<CharEdit> {
    TextEdit::between(base, target).map(CharEdit::from_text_edit)
}

fn merge_text_three_way(base: &str, local: &str, remote: &str) -> (String, bool) {
    if local == base {
        return (remote.to_string(), false);
    }
    if remote == base {
        return (local.to_string(), false);
    }
    if local == remote {
        return (local.to_string(), false);
    }
    let base_chars: Vec<char> = base.chars().collect();
    let (Some(left), Some(right)) = (char_edit(base, local), char_edit(base, remote)) else {
        return (local.to_string(), true);
    };
    if left.is_insert() && right.is_insert() && left.start == right.start {
        return (local.to_string(), true);
    }
    let (left, right) = if left.start < right.start {
        (left, right)
    } else if right.start < left.start {
        (right, left)
    } else if left.is_insert() && !right.is_insert() {
        (left, right)
    } else if right.is_insert() && !left.is_insert() {
        (right, left)
    } else {
        return (local.to_string(), true);
    };
    if left.end > right.start {
        // A true overlap (or an insertion strictly inside a replacement) has
        // no lossless single-string merge: keep the offline local text and
        // report the conflict with the remote copy preserved by the caller.
        return (local.to_string(), true);
    }
    let mut merged = Vec::with_capacity(base_chars.len() + left.insert.len() + right.insert.len());
    merged.extend_from_slice(&base_chars[..left.start.min(base_chars.len())]);
    merged.extend_from_slice(&left.insert);
    let between_start = left.end.min(base_chars.len());
    let between_end = right.start.min(base_chars.len()).max(between_start);
    merged.extend_from_slice(&base_chars[between_start..between_end]);
    merged.extend_from_slice(&right.insert);
    if right.end < base_chars.len() {
        merged.extend_from_slice(&base_chars[right.end..]);
    }
    (merged.into_iter().collect(), false)
}

fn block_shape(block: &Block) -> Block {
    let mut shape = block.clone();
    shape.text.clear();
    shape.rich_text.clear();
    shape.children.clear();
    shape.last_edited_time.clear();
    shape.last_edited_by.take();
    shape
}

fn block_structure_shape(block: &Block) -> Block {
    let mut shape = block_shape(block);
    shape.created_time.clear();
    shape
}

fn find_block<'a>(blocks: &'a [Block], id: &str) -> Option<&'a Block> {
    for block in blocks {
        if block.id == id {
            return Some(block);
        }
        if let Some(found) = find_block(&block.children, id) {
            return Some(found);
        }
    }
    None
}

fn conflict_text(block: &Block) -> String {
    serde_json::to_string(&block_shape(block)).unwrap_or_else(|_| block.text.clone())
}

fn merge_block_lists(
    base: &[Block],
    server: &[Block],
    local: &[Block],
    conflicts: &mut Vec<CrdtConflict>,
) -> Vec<Block> {
    let mut merged = Vec::new();
    for server_block in server {
        let base_block = find_block(base, &server_block.id);
        let local_block = find_block(local, &server_block.id);
        match (base_block, local_block) {
            (Some(base_block), Some(local_block)) => {
                let (text, text_conflict) = merge_text_three_way(
                    &base_block.text,
                    &local_block.text,
                    &server_block.text,
                );
                if text_conflict {
                    conflicts.push(CrdtConflict {
                        target: format!("block:{}", server_block.id),
                        base: base_block.text.clone(),
                        local: local_block.text.clone(),
                        remote: server_block.text.clone(),
                        resolution: "kept local text".to_string(),
                    });
                }
                let base_shape = block_shape(base_block);
                let server_shape = block_shape(server_block);
                let local_shape = block_shape(local_block);
                let mut merged_block = if local_shape != base_shape {
                    if server_shape != base_shape && local_shape != server_shape {
                        conflicts.push(CrdtConflict {
                            target: format!("block:{}", server_block.id),
                            base: conflict_text(base_block),
                            local: conflict_text(local_block),
                            remote: conflict_text(server_block),
                            resolution: "kept local block properties".to_string(),
                        });
                    }
                    local_block.clone()
                } else {
                    server_block.clone()
                };
                if merged_block.text != text {
                    merged_block.apply_plain_text(&text);
                }
                merged_block.children = merge_block_lists(
                    &base_block.children,
                    &server_block.children,
                    &local_block.children,
                    conflicts,
                );
                merged.push(merged_block);
            }
            (None, Some(local_block)) => {
                // Both sides independently have a block with the same id.
                merged.push(local_block.clone());
            }
            (None, None) => merged.push(server_block.clone()),
            (Some(base_block), None) => {
                // Local deleted this block. Respect the deletion if remote did
                // not change it; otherwise preserve the remote block and record
                // the divergence.
                if block_shape(base_block) == block_shape(server_block)
                    && base_block.text == server_block.text
                {
                    continue;
                }
                conflicts.push(CrdtConflict {
                    target: format!("block:{}", server_block.id),
                    base: conflict_text(base_block),
                    local: String::new(),
                    remote: conflict_text(server_block),
                    resolution: "kept remote block".to_string(),
                });
                merged.push(server_block.clone());
            }
        }
    }
    for local_block in local {
        if find_block(server, &local_block.id).is_some() {
            continue;
        }
        match find_block(base, &local_block.id) {
            Some(base_block) => {
                if block_shape(base_block) == block_shape(local_block)
                    && base_block.text == local_block.text
                {
                    continue;
                }
                conflicts.push(CrdtConflict {
                    target: format!("block:{}", local_block.id),
                    base: conflict_text(base_block),
                    local: conflict_text(local_block),
                    remote: String::new(),
                    resolution: "restored local block".to_string(),
                });
                merged.push(local_block.clone());
            }
            None => merged.push(local_block.clone()),
        }
    }
    merged
}

fn property_text(property: Option<&PageProperty>) -> String {
    property
        .and_then(|property| serde_json::to_string(property).ok())
        .unwrap_or_default()
}

fn merge_page_properties(
    base: &BTreeMap<String, PageProperty>,
    server: &BTreeMap<String, PageProperty>,
    local: &BTreeMap<String, PageProperty>,
    conflicts: &mut Vec<CrdtConflict>,
) -> BTreeMap<String, PageProperty> {
    let mut merged = server.clone();
    for (key, local_value) in local {
        let base_value = base.get(key);
        if base_value == Some(local_value) {
            continue;
        }
        let server_value = server.get(key);
        if server_value == Some(local_value) {
            continue;
        }
        if server_value == base_value {
            merged.insert(key.clone(), local_value.clone());
        } else {
            conflicts.push(CrdtConflict {
                target: format!("property:{key}"),
                base: property_text(base_value),
                local: property_text(Some(local_value)),
                remote: property_text(server_value),
                resolution: "kept local property".to_string(),
            });
            merged.insert(key.clone(), local_value.clone());
        }
    }
    for (key, base_value) in base {
        if local.contains_key(key) || !server.contains_key(key) {
            continue;
        }
        let server_value = server.get(key);
        if server_value == Some(base_value) {
            merged.remove(key);
        } else {
            conflicts.push(CrdtConflict {
                target: format!("property:{key}"),
                base: property_text(Some(base_value)),
                local: String::new(),
                remote: property_text(server_value),
                resolution: "kept remote property".to_string(),
            });
        }
    }
    merged
}

fn collect_block_structure(
    blocks: &[Block],
    parent: Option<&str>,
    out: &mut BTreeMap<String, (Option<String>, u32, Block)>,
) {
    for (position, block) in blocks.iter().enumerate() {
        out.insert(
            block.id.clone(),
            (
                parent.map(str::to_string),
                position as u32,
                block_structure_shape(block),
            ),
        );
        collect_block_structure(&block.children, Some(&block.id), out);
    }
}

fn block_structure_map(
    blocks: &[Block],
) -> BTreeMap<String, (Option<String>, u32, Block)> {
    let mut map = BTreeMap::new();
    collect_block_structure(blocks, None, &mut map);
    map
}
