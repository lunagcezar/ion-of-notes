//! Client-side Yrs session for the current page (spec-043).
//!
//! The editor still owns `Block.text`; this session derives a minimal diff from
//! the last known text, applies it to a Yrs document, and returns a compact
//! update for the server. Remote updates are applied back and projected into
//! the page.

use crate::model::{Block, Page, TextEdit, Workspace};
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

/// Result of rebasing local offline text edits across a generation reset.
#[derive(Debug, Clone)]
pub struct CrdtResetRebase {
    pub server_page: Page,
    pub page: Page,
    pub edits: Vec<CrdtRebasedEdit>,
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

    /// Rebuild from a checkpoint reset while preserving local block text edits
    /// made against the retired generation. Conflicts on the same block use
    /// the local text so an offline edit is not silently lost (spec 566).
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
        self.baseline_page(&server_page);
        let server_texts = flatten_block_texts(&server_page.blocks);
        let base_texts = flatten_block_texts(&base_page.blocks);
        let local_texts = flatten_block_texts(&local_page.blocks);
        let mut merged_page = server_page.clone();
        let mut edits = Vec::new();
        for (block_id, remote_text) in &server_texts {
            let Some(base_text) = base_texts.get(block_id) else {
                continue;
            };
            let Some(local_text) = local_texts.get(block_id) else {
                continue;
            };
            if local_text == base_text {
                continue;
            }
            // Local changed the block relative to the acknowledged baseline;
            // preserve the offline text over the reset snapshot (local wins
            // for same-block conflicts, remote unchanged blocks keep remote).
            let merged = local_text.clone();
            if &merged == remote_text {
                continue;
            }
            let before = self.doc.transact().state_vector();
            let text_ref = self.doc.get_or_insert_text(format!("block:{block_id}"));
            let current = text_ref.get_string(&self.doc.transact());
            if current != merged {
                let mut txn = self.doc.transact_mut();
                if !current.is_empty() {
                    text_ref.remove_range(&mut txn, 0, current.len() as u32);
                }
                if !merged.is_empty() {
                    text_ref.insert(&mut txn, 0, &merged);
                }
            }
            let update = self.doc.transact().encode_diff_v1(&before);
            set_block_text_recursive(&mut merged_page.blocks, block_id, &merged);
            self.last_text.insert(block_id.clone(), merged.clone());
            self.last_chars
                .insert(block_id.clone(), merged.chars().count());
            edits.push(CrdtRebasedEdit {
                block_id: block_id.clone(),
                text: merged,
                update,
            });
        }
        Ok(CrdtResetRebase {
            server_page,
            page: merged_page,
            edits,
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

fn set_block_text_recursive(blocks: &mut [Block], block_id: &str, text: &str) -> bool {
    for block in blocks {
        if block.id == block_id {
            block.apply_plain_text(text);
            return true;
        }
        if set_block_text_recursive(&mut block.children, block_id, text) {
            return true;
        }
    }
    false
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
