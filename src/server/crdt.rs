//! Server-side Yrs text CRDT per page (spec-042).
//!
//! The page/block structure stays REST-owned; the CRDT merges the page title
//! and each block's plain text. The merged text is projected back into the
//! workspace snapshot after every update, so a restart can re-seed from the
//! durable page document.

use crate::lock::LockExt;
#[cfg(any(feature = "desktop", feature = "android"))]
use crate::model::DataSource;
use crate::model::{Block, Page, PageProperty, ParentDto, Workspace};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Doc, GetString, Map, MapRef, ReadTxn, StateVector, Text, TextRef, Transact, TransactionMut,
    Update,
};

/// A block's position in the page structure CRDT.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockStructure {
    pub parent_id: Option<String>,
    pub position: u32,
    /// The block without children; children are separate entries.
    pub block: Block,
}

/// A data-source row register. `deleted` is used for explicit removal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RowRegister {
    pub data_source_id: String,
    pub page: Page,
    pub deleted: bool,
}

struct StoredDoc {
    doc: Doc,
    /// True after a client synchronized, applied an update, or a persisted
    /// state was installed. History must then be preserved for convergence.
    preserve_history: bool,
    /// True once the document is a history-preserving generation (not a lazy
    /// snapshot seed). Generation documents can continue in place under their
    /// own client id without copying the complete history (spec 559).
    generation: bool,
}

/// Result of a CRDT sync including the checkpoint generation that must be
/// echoed on later syncs so stale clients can be told to reset (spec 563).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrdtSyncOutcome {
    pub update: Vec<u8>,
    pub state_vector: Vec<u8>,
    pub generation: u64,
    pub reset_required: bool,
}

/// Result of applying one CRDT update, including checkpoint generation state
/// so the caller can reset its local document if the server compacted it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrdtUpdateOutcome {
    pub update: Vec<u8>,
    pub generation: u64,
    pub reset_required: bool,
    pub workspace_revision: u64,
    pub base_revision_digest: String,
    pub workspace_revision_digest: String,
}

const CRDT_META_ROOT: &str = "ion_meta";
const CRDT_GENERATION_KEY: &str = "generation";
const CRDT_CHECKPOINT_OPS_KEY: &str = "checkpoint_ops";
const DEFAULT_CHECKPOINT_HISTORY_OPS: usize = 4_096;

/// In-memory CRDT documents keyed by page id.
#[derive(Clone)]
pub struct CrdtStore {
    docs: Arc<Mutex<BTreeMap<String, StoredDoc>>>,
    checkpoint_history_ops: Arc<AtomicUsize>,
}

impl Default for CrdtStore {
    fn default() -> Self {
        Self {
            docs: Arc::new(Mutex::new(BTreeMap::new())),
            checkpoint_history_ops: Arc::new(AtomicUsize::new(DEFAULT_CHECKPOINT_HISTORY_OPS)),
        }
    }
}

/// One prepared history-preserving generation document and the update that
/// transforms the previous generation into it.
pub(super) struct PreparedReseed {
    pub(super) page_id: String,
    pub(super) doc: Doc,
    pub(super) update: Vec<u8>,
    pub(super) reset: bool,
    pub(super) generation: u64,
    preserve_history: bool,
}

/// Reseed work computed before persistence and installed only after commit.
#[derive(Default)]
pub(super) struct CrdtReseedPlan {
    pub(super) docs: Vec<PreparedReseed>,
    pub(super) resets: Vec<String>,
}

impl CrdtReseedPlan {
    pub(super) fn checkpoint_notices(&self) -> Vec<(String, Vec<u8>, u64)> {
        self.docs
            .iter()
            .filter(|prepared| prepared.reset)
            .map(|prepared| {
                (
                    prepared.page_id.clone(),
                    prepared.update.clone(),
                    prepared.generation,
                )
            })
            .collect()
    }
}

impl PreparedReseed {
    pub(super) fn encoded_state(&self) -> Vec<u8> {
        encode_document_state(&self.doc)
    }
}

impl CrdtStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the retained-history operation budget before a checkpoint is
    /// installed when the next mutation or authoritative replacement runs.
    pub fn set_checkpoint_history_ops(&self, operations: usize) {
        self.checkpoint_history_ops
            .store(operations, Ordering::Relaxed);
    }

    /// Current retained-history operation budget.
    pub fn checkpoint_history_ops(&self) -> usize {
        self.checkpoint_history_ops.load(Ordering::Relaxed)
    }

    /// Whether a CRDT document is already seeded for this page.
    pub fn contains_page(&self, page_id: &str) -> bool {
        self.docs.lock_or_log().contains_key(page_id)
    }

    /// Current checkpoint generation for a page, if it is seeded.
    pub fn generation(&self, page_id: &str) -> Option<u64> {
        self.docs
            .lock_or_log()
            .get(page_id)
            .map(|stored| document_generation(&stored.doc))
    }

    /// Create the CRDT document from the current page snapshot if needed.
    pub fn ensure_page(&self, workspace: &Workspace, page_id: &str) -> Result<(), String> {
        let mut docs = self.docs.lock_or_log();
        if docs.contains_key(page_id) {
            return Ok(());
        }
        let page = workspace
            .page(page_id)
            .ok_or_else(|| format!("page not found: {page_id}"))?;
        let doc = Doc::with_client_id(lazy_seed_client_id(page_id, workspace.version, page));
        seed_document_snapshot(&doc, page, workspace)?;
        docs.insert(
            page_id.to_string(),
            StoredDoc {
                doc,
                preserve_history: false,
                generation: false,
            },
        );
        Ok(())
    }

    /// Return the update after `state_vector` plus the current state vector.
    pub fn sync(
        &self,
        workspace: &Workspace,
        page_id: &str,
        state_vector: Option<&[u8]>,
    ) -> Result<(Vec<u8>, Vec<u8>), String> {
        self.sync_with_generation(workspace, page_id, state_vector, None)
            .map(|outcome| (outcome.update, outcome.state_vector))
    }

    /// Return a sync outcome carrying the checkpoint generation and whether
    /// the caller must discard its previous document before applying the full
    /// snapshot update.
    pub fn sync_with_generation(
        &self,
        workspace: &Workspace,
        page_id: &str,
        state_vector: Option<&[u8]>,
        known_generation: Option<u64>,
    ) -> Result<CrdtSyncOutcome, String> {
        self.ensure_page(workspace, page_id)?;
        let mut docs = self.docs.lock_or_log();
        let stored = docs
            .get_mut(page_id)
            .ok_or_else(|| format!("page not found: {page_id}"))?;
        stored.preserve_history = true;
        let generation = document_generation(&stored.doc);
        let reset_required = match known_generation {
            Some(known) => known != generation,
            None => generation > 0 && state_vector.is_some(),
        };
        let txn = stored.doc.transact();
        let update = if reset_required {
            txn.encode_diff_v1(&StateVector::default())
        } else {
            match state_vector {
                Some(bytes) => {
                    let state_vector =
                        StateVector::decode_v1(bytes).map_err(|error| error.to_string())?;
                    txn.encode_diff_v1(&state_vector)
                }
                None => txn.encode_diff_v1(&StateVector::default()),
            }
        };
        Ok(CrdtSyncOutcome {
            update,
            state_vector: txn.state_vector().encode_v1(),
            generation,
            reset_required,
        })
    }

    /// Whether the document has accumulated more retained history operations
    /// than the configured checkpoint budget.
    pub(super) fn checkpoint_needed(&self, page_id: &str) -> bool {
        let docs = self.docs.lock_or_log();
        let Some(stored) = docs.get(page_id) else {
            return false;
        };
        let limit = u64::try_from(self.checkpoint_history_ops()).unwrap_or(u64::MAX);
        history_operations(&stored.doc) > limit
    }

    /// Apply one update and return the same update for broadcasting.
    pub fn apply_update(
        &self,
        workspace: &Workspace,
        page_id: &str,
        update: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.ensure_page(workspace, page_id)?;
        let decoded = Update::decode_v1(update).map_err(|error| error.to_string())?;
        self.apply_decoded_update(page_id, decoded)?;
        Ok(update.to_vec())
    }

    pub(super) fn apply_decoded_update(&self, page_id: &str, update: Update) -> Result<(), String> {
        let mut docs = self.docs.lock_or_log();
        let stored = docs
            .get_mut(page_id)
            .ok_or_else(|| format!("page not found: {page_id}"))?;
        {
            let mut txn = stored.doc.transact_mut();
            txn.apply_update(update)
                .map_err(|error| error.to_string())?;
        }
        stored.preserve_history = true;
        Ok(())
    }

    /// Project the merged title, block structure/text, page properties and
    /// data-source rows back into the workspace page.
    pub fn project(&self, workspace: &mut Workspace, page_id: &str) -> Result<(), String> {
        let docs = self.docs.lock_or_log();
        let doc = &docs
            .get(page_id)
            .ok_or_else(|| format!("page not found: {page_id}"))?
            .doc;
        let title = doc.get_or_insert_text("title");
        let mut page = workspace
            .page(page_id)
            .cloned()
            .ok_or_else(|| format!("page not found: {page_id}"))?;
        project_page_objects(doc, &mut page)?;
        let mut texts = BTreeMap::new();
        crate::crdt_text::collect_block_texts(doc, &page.blocks, &mut texts);
        let txn = doc.transact();
        crate::crdt_text::project_blocks(&texts, &txn, &mut page.blocks);
        page.title = title.get_string(&txn);
        drop(txn);
        page.updated_at = crate::model::now_label();
        if let Some(slot) = workspace.page_mut(page_id) {
            *slot = page;
        }
        workspace.blocks_changed();
        project_page_rows(doc, workspace, page_id)?;
        Ok(())
    }

    fn prepare_reseed_entry(
        docs: &mut BTreeMap<String, StoredDoc>,
        workspace: &Workspace,
        page_id: &str,
        checkpoint_ops: u64,
    ) -> Result<Option<PreparedReseed>, String> {
        let Some(page) = workspace.page(page_id) else {
            return Ok(None);
        };
        let Some(old) = docs.get(page_id) else {
            return Ok(None);
        };
        let was_preserved = old.preserve_history;
        let was_generation = old.generation;
        let mut prepared = if !was_preserved || was_generation {
            // No client or persisted state has ever observed this local seed,
            // or the document is already a generation: apply the delta in
            // place under its existing client id and monotonic clock instead
            // of copying the complete history into a new document (spec 559).
            let old_stored = docs.remove(page_id).expect("checked stored document");
            let old_state = {
                let txn = old_stored.doc.transact();
                txn.state_vector()
            };
            if let Err(error) = replace_page_snapshot(&old_stored.doc, page, workspace) {
                docs.insert(page_id.to_string(), old_stored);
                return Err(error);
            }
            let update = {
                let txn = old_stored.doc.transact();
                txn.encode_diff_v1(&old_state)
            };
            let generation = document_generation(&old_stored.doc);
            PreparedReseed {
                page_id: page_id.to_string(),
                doc: old_stored.doc,
                update,
                reset: false,
                generation,
                preserve_history: true,
            }
        } else {
            // A lazily seeded document that a client has already synchronized
            // moves to a fresh history-preserving generation client id once.
            let new_doc = build_generation_doc(&old.doc, workspace, page_id)?
                .ok_or_else(|| format!("page not found: {page_id}"))?;
            replace_page_snapshot(&new_doc, page, workspace)?;
            let update = generation_update(&old.doc, &new_doc);
            let generation = document_generation(&new_doc);
            PreparedReseed {
                page_id: page_id.to_string(),
                doc: new_doc,
                update,
                reset: false,
                generation,
                preserve_history: true,
            }
        };
        if history_operations(&prepared.doc) > checkpoint_ops {
            match build_checkpoint_prepared(page_id, &prepared.doc, page, workspace) {
                Ok(checkpoint) => prepared = checkpoint,
                Err(error) => {
                    if !was_preserved || was_generation {
                        docs.insert(
                            page_id.to_string(),
                            StoredDoc {
                                doc: prepared.doc,
                                preserve_history: was_preserved,
                                generation: was_generation,
                            },
                        );
                    }
                    return Err(error);
                }
            }
        }
        Ok(Some(prepared))
    }

    /// Plan a fresh compact checkpoint document for the current authoritative
    /// page without replacing the active document until persistence commits.
    pub(super) fn plan_checkpoint_page(
        &self,
        workspace: &Workspace,
        page_id: &str,
    ) -> Result<Option<PreparedReseed>, String> {
        let docs = self.docs.lock_or_log();
        let Some(old) = docs.get(page_id) else {
            return Ok(None);
        };
        let Some(page) = workspace.page(page_id) else {
            return Ok(None);
        };
        build_checkpoint_prepared(page_id, &old.doc, page, workspace).map(Some)
    }

    /// Plan one page's history-preserving generation document for a new
    /// authoritative snapshot.
    pub(super) fn plan_reseed_page(
        &self,
        workspace: &Workspace,
        page_id: &str,
    ) -> Result<CrdtReseedPlan, String> {
        let mut docs = self.docs.lock_or_log();
        if !docs.contains_key(page_id) {
            return Ok(CrdtReseedPlan::default());
        }
        if workspace.page(page_id).is_none() {
            return Ok(CrdtReseedPlan {
                docs: Vec::new(),
                resets: vec![page_id.to_string()],
            });
        }
        let checkpoint_ops = u64::try_from(self.checkpoint_history_ops()).unwrap_or(u64::MAX);
        let prepared = Self::prepare_reseed_entry(&mut docs, workspace, page_id, checkpoint_ops)?;
        Ok(CrdtReseedPlan {
            docs: prepared.into_iter().collect(),
            resets: Vec::new(),
        })
    }

    /// Plan every existing CRDT document after a whole-workspace replace.
    pub(super) fn plan_reseed_all(&self, workspace: &Workspace) -> Result<CrdtReseedPlan, String> {
        let mut docs = self.docs.lock_or_log();
        let ids: Vec<String> = docs.keys().cloned().collect();
        let checkpoint_ops = u64::try_from(self.checkpoint_history_ops()).unwrap_or(u64::MAX);
        let mut plan = CrdtReseedPlan::default();
        for page_id in ids {
            if workspace.page(&page_id).is_none() {
                plan.resets.push(page_id);
                continue;
            }
            if let Some(prepared) =
                Self::prepare_reseed_entry(&mut docs, workspace, &page_id, checkpoint_ops)?
            {
                plan.docs.push(prepared);
            }
        }
        Ok(plan)
    }

    /// Install a prepared reseed plan after its persistence transaction commits.
    pub(super) fn apply_reseed_plan(&self, plan: CrdtReseedPlan) {
        let mut docs = self.docs.lock_or_log();
        for page_id in plan.resets {
            docs.remove(&page_id);
        }
        for prepared in plan.docs {
            docs.insert(
                prepared.page_id,
                StoredDoc {
                    doc: prepared.doc,
                    preserve_history: prepared.preserve_history,
                    generation: true,
                },
            );
        }
    }

    /// Serialize the complete state (all histories) of one in-memory document.
    pub(super) fn encoded_document_state(&self, page_id: &str) -> Option<Vec<u8>> {
        let docs = self.docs.lock_or_log();
        docs.get(page_id)
            .map(|stored| encode_document_state(&stored.doc))
    }

    /// Install an authoritative document state, replacing any local copy.
    pub(super) fn install_document_state(&self, page_id: &str, bytes: &[u8]) -> Result<(), String> {
        let doc = decode_document_state(bytes)?;
        self.docs.lock_or_log().insert(
            page_id.to_string(),
            StoredDoc {
                doc,
                preserve_history: true,
                generation: true,
            },
        );
        Ok(())
    }

    /// Replace the local document cache with authoritative stored states.
    pub(super) fn replace_documents(&self, documents: &[(String, Vec<u8>)]) -> Result<(), String> {
        let mut docs = BTreeMap::new();
        for (page_id, bytes) in documents {
            docs.insert(
                page_id.clone(),
                StoredDoc {
                    doc: decode_document_state(bytes)?,
                    preserve_history: true,
                    generation: true,
                },
            );
        }
        *self.docs.lock_or_log() = docs;
        Ok(())
    }

    /// Drop documents whose pages no longer exist in the workspace.
    pub(super) fn reset_missing(&self, workspace: &Workspace) {
        self.docs
            .lock_or_log()
            .retain(|page_id, _| workspace.page(page_id).is_some());
    }

    /// Page ids that currently have an in-memory CRDT document.
    pub(super) fn page_ids(&self) -> Vec<String> {
        self.docs.lock_or_log().keys().cloned().collect()
    }

    /// Rebuild one page's CRDT document for a new authoritative snapshot.
    ///
    /// Unobserved lazy seeds and existing generation documents apply the new
    /// snapshot in place under their own client id and monotonic clocks. A
    /// lazily seeded document that a client already synchronized moves once to
    /// a fresh history-preserving generation with a new client id, so clients
    /// holding the previous document receive deletions and insertions and
    /// converge instead of merging duplicate baseline operations. Missing
    /// documents are simply dropped so they seed lazily.
    pub fn reseed_page(&self, workspace: &Workspace, page_id: &str) -> Result<(), String> {
        let plan = self.plan_reseed_page(workspace, page_id)?;
        self.apply_reseed_plan(plan);
        Ok(())
    }

    /// Rebuild every existing CRDT document after a whole-workspace replace.
    pub fn reseed_all(&self, workspace: &Workspace) -> Result<(), String> {
        let plan = self.plan_reseed_all(workspace)?;
        self.apply_reseed_plan(plan);
        Ok(())
    }

    /// Drop one document so the next sync re-seeds from the page snapshot.
    pub fn reset_page(&self, page_id: &str) {
        self.docs.lock_or_log().remove(page_id);
    }

    /// Drop every document (used after a whole-workspace replace).
    pub fn reset_all(&self) {
        self.docs.lock_or_log().clear();
    }
}

/// Seed one document with the current page snapshot (title, block text,
/// structure, properties and rows).
fn seed_document_snapshot(doc: &Doc, page: &Page, workspace: &Workspace) -> Result<(), String> {
    let title = doc.get_or_insert_text("title");
    let texts = crate::crdt_text::collect_text_snapshots(doc, &page.blocks);
    {
        let mut txn = doc.transact_mut();
        title.insert(&mut txn, 0, &page.title);
        for (_, text, value) in texts {
            if !value.is_empty() {
                text.insert(&mut txn, 0, &value);
            }
        }
    }
    seed_page_objects(doc, page, workspace)
}

fn document_meta_value(doc: &Doc, key: &str) -> Option<String> {
    // Root types are client-local declarations; materialize the metadata map
    // before reading so a decoded checkpoint resolves its typed root (spec 563).
    let meta = doc.get_or_insert_map(CRDT_META_ROOT);
    let txn = doc.transact();
    meta.get(&txn, key).map(|value| value.to_string(&txn))
}

fn document_generation(doc: &Doc) -> u64 {
    document_meta_value(doc, CRDT_GENERATION_KEY)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

fn document_checkpoint_ops(doc: &Doc) -> u64 {
    document_meta_value(doc, CRDT_CHECKPOINT_OPS_KEY)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

fn document_operation_count(doc: &Doc) -> u64 {
    let txn = doc.transact();
    txn.state_vector()
        .iter()
        .map(|(_, clock)| u64::from(*clock))
        .sum()
}

/// Operations added after the last checkpoint baseline.
fn history_operations(doc: &Doc) -> u64 {
    document_operation_count(doc).saturating_sub(document_checkpoint_ops(doc))
}

/// Build a compact fresh checkpoint document from the current page snapshot.
/// The metadata root records both the new generation and the operation count
/// baseline so repeated updates compact only after the retained-history budget
/// is exceeded again.
fn build_checkpoint_doc(
    workspace: &Workspace,
    page_id: &str,
    page: &Page,
    generation: u64,
    old_fingerprint: &[u8],
) -> Result<Doc, String> {
    let client_id = seed_client_id_with_domain(
        b"ion-of-notes-crdt-checkpoint:",
        page_id,
        workspace.version,
        page,
        old_fingerprint,
    );
    let doc = Doc::with_client_id(client_id);
    seed_document_snapshot(&doc, page, workspace)?;
    let meta = doc.get_or_insert_map(CRDT_META_ROOT);
    {
        let mut txn = doc.transact_mut();
        meta.insert(&mut txn, CRDT_GENERATION_KEY, generation.to_string());
    }
    {
        let mut txn = doc.transact_mut();
        meta.insert(&mut txn, CRDT_CHECKPOINT_OPS_KEY, "0");
    }
    // The second write is itself one operation; recording total + 1 makes the
    // stored baseline equal the operation count after this transaction.
    let total = document_operation_count(&doc);
    {
        let mut txn = doc.transact_mut();
        meta.insert(
            &mut txn,
            CRDT_CHECKPOINT_OPS_KEY,
            total.saturating_add(1).to_string(),
        );
    }
    Ok(doc)
}

fn build_checkpoint_prepared(
    page_id: &str,
    old: &Doc,
    page: &Page,
    workspace: &Workspace,
) -> Result<PreparedReseed, String> {
    let generation = document_generation(old).saturating_add(1);
    let fingerprint = document_fingerprint(old);
    let doc = build_checkpoint_doc(workspace, page_id, page, generation, &fingerprint)?;
    let update = encode_document_state(&doc);
    Ok(PreparedReseed {
        page_id: page_id.to_string(),
        doc,
        update,
        reset: true,
        generation,
        preserve_history: true,
    })
}

/// Encode a complete Yrs document state (all operations/history) for durable
/// authoritative cluster storage.
pub(super) fn encode_document_state(doc: &Doc) -> Vec<u8> {
    let txn = doc.transact();
    txn.encode_state_as_update_v1(&StateVector::default())
}

/// Decode a persisted authoritative Yrs document state into a fresh document.
fn decode_document_state(bytes: &[u8]) -> Result<Doc, String> {
    let update = Update::decode_v1(bytes).map_err(|error| error.to_string())?;
    let doc = Doc::new();
    doc.transact_mut()
        .apply_update(update)
        .map_err(|error| error.to_string())?;
    Ok(doc)
}

/// Encode the operations that transform `old` into a history-preserving
/// generation document `new`.
fn generation_update(old: &Doc, new: &Doc) -> Vec<u8> {
    let old_state = {
        let txn = old.transact();
        txn.state_vector()
    };
    let txn = new.transact();
    txn.encode_diff_v1(&old_state)
}

/// Build a fresh generation document from an existing document's history.
/// Returns `None` when the page no longer exists in the workspace.
fn build_generation_doc(
    old: &Doc,
    workspace: &Workspace,
    page_id: &str,
) -> Result<Option<Doc>, String> {
    let Some(page) = workspace.page(page_id) else {
        return Ok(None);
    };
    let generation = seed_client_id(page_id, workspace.version, page, &document_fingerprint(old));
    let doc = Doc::with_client_id(generation);
    let state = {
        let txn = old.transact();
        txn.encode_diff_v1(&StateVector::default())
    };
    if !state.is_empty() {
        let update = Update::decode_v1(&state).map_err(|error| error.to_string())?;
        doc.transact_mut()
            .apply_update(update)
            .map_err(|error| error.to_string())?;
    }
    Ok(Some(doc))
}

/// Apply a new page snapshot to a generation document using its own fresh
/// client id: replace changed text contents and map entries with insert/delete
/// ops while leaving unchanged entries in place so repeated replacements do
/// not re-encode the whole page history.
fn replace_page_snapshot(doc: &Doc, page: &Page, workspace: &Workspace) -> Result<(), String> {
    let title = doc.get_or_insert_text("title");
    let texts = crate::crdt_text::collect_text_snapshots(doc, &page.blocks);
    let structure = doc.get_or_insert_map("structure");
    let properties = doc.get_or_insert_map("properties");
    let rows = doc.get_or_insert_map("rows");
    let current_title = {
        let txn = doc.transact();
        title.get_string(&txn)
    };
    let current_texts: Vec<(TextRef, String)> = {
        let txn = doc.transact();
        texts
            .iter()
            .map(|(_, text, _)| (text.clone(), text.get_string(&txn)))
            .collect()
    };
    let current_structure: BTreeMap<String, String> = {
        let txn = doc.transact();
        structure
            .iter(&txn)
            .map(|(key, value)| (key.to_string(), value.to_string(&txn)))
            .collect()
    };
    let current_properties: BTreeMap<String, String> = {
        let txn = doc.transact();
        properties
            .iter(&txn)
            .map(|(key, value)| (key.to_string(), value.to_string(&txn)))
            .collect()
    };
    let current_rows: BTreeMap<String, String> = {
        let txn = doc.transact();
        rows.iter(&txn)
            .map(|(key, value)| (key.to_string(), value.to_string(&txn)))
            .collect()
    };
    let mut desired_structure = BTreeMap::new();
    collect_structure_entries(&page.blocks, None, &mut desired_structure)?;
    let mut desired_properties = BTreeMap::new();
    for (key, property) in &page.properties {
        desired_properties.insert(
            key.clone(),
            serde_json::to_string(property).map_err(|error| error.to_string())?,
        );
    }
    let desired_rows = desired_row_entries(workspace, &page.id)?;

    let mut txn = doc.transact_mut();
    apply_text_snapshot(&title, &mut txn, &current_title, &page.title);
    for ((_, text, value), (_, current)) in texts.iter().zip(current_texts.iter()) {
        apply_text_snapshot(text, &mut txn, current, value);
    }
    for key in current_structure.keys() {
        if !desired_structure.contains_key(key) {
            structure.remove(&mut txn, key);
        }
    }
    for (key, value) in &desired_structure {
        if current_structure.get(key) != Some(value) {
            structure.insert(&mut txn, key.clone(), value.clone());
        }
    }
    for key in current_properties.keys() {
        if !desired_properties.contains_key(key) {
            properties.remove(&mut txn, key);
        }
    }
    for (key, value) in &desired_properties {
        if current_properties.get(key) != Some(value) {
            properties.insert(&mut txn, key.clone(), value.clone());
        }
    }
    for key in current_rows.keys() {
        if !desired_rows.contains_key(key) {
            rows.remove(&mut txn, key);
        }
    }
    for (key, value) in &desired_rows {
        if current_rows.get(key) != Some(value) {
            rows.insert(&mut txn, key.clone(), value.clone());
        }
    }
    drop(txn);
    Ok(())
}

/// Apply the minimal character edit from `current` to `desired` so concurrent
/// insertions keep their position across a REST snapshot reseed instead of
/// being anchored before a delete-all/reinsert pair (spec 0696).
fn apply_text_snapshot(
    text: &TextRef,
    txn: &mut yrs::TransactionMut<'_>,
    current: &str,
    desired: &str,
) {
    if current == desired {
        return;
    }
    for edit in crate::model::TextEdit::diff_between(current, desired)
        .into_iter()
        .rev()
    {
        let start = char_byte_index(current, edit.at);
        let end = char_byte_index(current, edit.at.saturating_add(edit.delete));
        if end > start {
            // Yrs documents use OffsetKind::Bytes by default: remove by UTF-8
            // byte length, not character count (spec-444).
            text.remove_range(txn, start as u32, (end - start) as u32);
        }
        if !edit.insert.is_empty() {
            text.insert(txn, start as u32, &edit.insert);
        }
    }
}

fn char_byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(index, _)| index)
        .unwrap_or(text.len())
}

fn collect_structure_entries(
    blocks: &[Block],
    parent_id: Option<&str>,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    for (position, block) in blocks.iter().enumerate() {
        let mut stored = block.clone();
        stored.children.clear();
        let entry = BlockStructure {
            parent_id: parent_id.map(str::to_string),
            position: position as u32,
            block: stored,
        };
        let json = serde_json::to_string(&entry).map_err(|error| error.to_string())?;
        out.insert(block.id.clone(), json);
        collect_structure_entries(&block.children, Some(block.id.as_str()), out)?;
    }
    Ok(())
}

fn desired_row_entries(
    workspace: &Workspace,
    page_id: &str,
) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for data_source in &workspace.data_sources {
        let belongs = page_of_parent(workspace, &data_source.database_parent).as_deref()
            == Some(page_id)
            || page_of_parent(workspace, &data_source.parent).as_deref() == Some(page_id);
        if !belongs {
            continue;
        }
        for row in &data_source.rows {
            let entry = RowRegister {
                data_source_id: data_source.id.clone(),
                page: row.clone(),
                deleted: false,
            };
            let json = serde_json::to_string(&entry).map_err(|error| error.to_string())?;
            out.insert(format!("{}/{}", data_source.id, row.id), json);
        }
    }
    Ok(out)
}

/// Canonical digest of the old document state (state vector plus sorted root
/// values). Identical histories produce identical generation ids; divergent
/// histories never reuse the same id (spec-451).
fn document_fingerprint(doc: &Doc) -> Vec<u8> {
    let txn = doc.transact();
    let mut roots: Vec<(String, String)> = txn
        .root_refs()
        .filter(|(name, _)| *name != CRDT_META_ROOT)
        .map(|(name, out)| {
            let value = match out {
                yrs::Out::YText(text) => format!("text:{}", text.get_string(&txn)),
                yrs::Out::YMap(map) => {
                    let mut entries: Vec<(String, String)> = map
                        .iter(&txn)
                        .map(|(key, value)| (key.to_string(), value.to_string(&txn)))
                        .collect();
                    entries.sort();
                    format!("map:{entries:?}")
                }
                other => format!("other:{}", other.to_string(&txn)),
            };
            (name.to_string(), value)
        })
        .collect();
    roots.sort();
    let mut state: Vec<(u64, u32)> = txn
        .state_vector()
        .iter()
        .map(|(client, clock)| (client.get(), *clock))
        .collect();
    state.sort_unstable();
    let mut bytes = Vec::new();
    for (client, clock) in state {
        bytes.extend_from_slice(&client.to_le_bytes());
        bytes.extend_from_slice(&clock.to_le_bytes());
    }
    bytes.push(0xff);
    for (name, value) in roots {
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(value.as_bytes());
        bytes.push(0);
    }
    bytes
}

/// Seed client id for one page generation. The authoritative revision,
/// snapshot content and old document fingerprint are part of the identity, so
/// a reset never reuses a prior id/clocks or collides with a divergent history.
fn seed_client_id(page_id: &str, revision: u64, page: &Page, history: &[u8]) -> u64 {
    seed_client_id_with_domain(b"ion-of-notes-crdt-seed:", page_id, revision, page, history)
}

/// A fresh lazy document has different construction history (only snapshot
/// inserts, no replacement deletes) from a history-preserving generation, so
/// it must not share the generation client id (spec-445).
fn lazy_seed_client_id(page_id: &str, revision: u64, page: &Page) -> u64 {
    seed_client_id_with_domain(
        b"ion-of-notes-crdt-lazy-seed:",
        page_id,
        revision,
        page,
        &[],
    )
}

fn seed_client_id_with_domain(
    domain: &[u8],
    page_id: &str,
    revision: u64,
    page: &Page,
    history: &[u8],
) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let bytes = serde_json::to_vec(page).unwrap_or_default();
    for byte in domain
        .iter()
        .chain(page_id.as_bytes())
        .chain(&revision.to_le_bytes())
        .chain(&bytes)
        .chain(history)
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    // Yrs client ids are 53-bit non-zero values.
    let hash = hash & ((1u64 << 53) - 1);
    if hash == 0 { 1 } else { hash }
}

/// Seed the structure, property and row maps for one page.
pub(crate) fn seed_page_objects(
    doc: &Doc,
    page: &Page,
    workspace: &Workspace,
) -> Result<(), String> {
    let structure = doc.get_or_insert_map("structure");
    let properties = doc.get_or_insert_map("properties");
    let rows = doc.get_or_insert_map("rows");
    let mut txn = doc.transact_mut();
    seed_structure(&structure, &mut txn, &page.blocks, None)?;
    for (key, property) in &page.properties {
        let json = serde_json::to_string(property).map_err(|error| error.to_string())?;
        properties.insert(&mut txn, key.clone(), json);
    }
    seed_rows(workspace, &page.id, &rows, &mut txn)
}

/// Project structural blocks and page properties from the Yrs maps.
pub(crate) fn project_page_objects(doc: &Doc, page: &mut Page) -> Result<(), String> {
    let structure = doc.get_or_insert_map("structure");
    let properties = doc.get_or_insert_map("properties");
    let blocks = {
        let txn = doc.transact();
        project_structure(&structure, &txn)?
    };
    page.blocks = blocks;
    let txn = doc.transact();
    page.properties = project_properties(&properties, &txn)?;
    Ok(())
}

/// Project data-source rows for one page into the workspace.
pub(crate) fn project_page_rows(
    doc: &Doc,
    workspace: &mut Workspace,
    page_id: &str,
) -> Result<(), String> {
    let _ = page_id;
    let rows = doc.get_or_insert_map("rows");
    let txn = doc.transact();
    let registers = project_rows(&rows, &txn)?;
    drop(txn);
    apply_rows(workspace, &registers);
    Ok(())
}

/// Set one block structure entry and return the full document update.
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn set_structure(
    doc: &Doc,
    block: &Block,
    parent_id: Option<&str>,
    position: u32,
) -> Result<Vec<u8>, String> {
    let mut stored = block.clone();
    stored.children.clear();
    let entry = BlockStructure {
        parent_id: parent_id.map(str::to_string),
        position,
        block: stored,
    };
    let json = serde_json::to_string(&entry).map_err(|error| error.to_string())?;
    let map = doc.get_or_insert_map("structure");
    let mut txn = doc.transact_mut();
    map.insert(&mut txn, block.id.clone(), json);
    Ok(txn.encode_diff_v1(&StateVector::default()))
}

/// Remove one block structure entry.
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn remove_structure(doc: &Doc, block_id: &str) -> Vec<u8> {
    let map = doc.get_or_insert_map("structure");
    let mut txn = doc.transact_mut();
    map.remove(&mut txn, block_id);
    txn.encode_diff_v1(&StateVector::default())
}

/// Set one page property.
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn set_property(
    doc: &Doc,
    key: &str,
    property: &PageProperty,
) -> Result<Vec<u8>, String> {
    let json = serde_json::to_string(property).map_err(|error| error.to_string())?;
    let map = doc.get_or_insert_map("properties");
    let mut txn = doc.transact_mut();
    map.insert(&mut txn, key.to_string(), json);
    Ok(txn.encode_diff_v1(&StateVector::default()))
}

/// Remove one page property.
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn remove_property(doc: &Doc, key: &str) -> Vec<u8> {
    let map = doc.get_or_insert_map("properties");
    let mut txn = doc.transact_mut();
    map.remove(&mut txn, key);
    txn.encode_diff_v1(&StateVector::default())
}

/// Set one data-source row register.
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn set_row(doc: &Doc, data_source_id: &str, row: &Page) -> Result<Vec<u8>, String> {
    let entry = RowRegister {
        data_source_id: data_source_id.to_string(),
        page: row.clone(),
        deleted: false,
    };
    let json = serde_json::to_string(&entry).map_err(|error| error.to_string())?;
    let map = doc.get_or_insert_map("rows");
    let mut txn = doc.transact_mut();
    map.insert(&mut txn, format!("{data_source_id}/{}", row.id), json);
    Ok(txn.encode_diff_v1(&StateVector::default()))
}

/// Mark one data-source row register deleted.
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn remove_row(doc: &Doc, data_source_id: &str, row_id: &str) -> Vec<u8> {
    let entry = RowRegister {
        data_source_id: data_source_id.to_string(),
        page: Page::new(row_id, "", ""),
        deleted: true,
    };
    let map = doc.get_or_insert_map("rows");
    let mut txn = doc.transact_mut();
    if let Ok(json) = serde_json::to_string(&entry) {
        map.insert(&mut txn, format!("{data_source_id}/{row_id}"), json);
    }
    txn.encode_diff_v1(&StateVector::default())
}

/// Plan one page's structural/property/row changes as a single Yrs update.
///
/// Returns `None` when the change includes fields outside this CRDT scope
/// (title, page flags, data-source schema) so the caller can use the REST
/// path instead.
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) fn plan_page_changes(
    doc: &Doc,
    old: &Page,
    new: &Page,
    old_workspace: &Workspace,
    new_workspace: &Workspace,
) -> Result<Option<Vec<u8>>, String> {
    if old.title != new.title || !page_meta_equal(old, new) {
        return Ok(None);
    }
    let old_blocks = flatten_blocks(&old.blocks, None);
    let new_blocks = flatten_blocks(&new.blocks, None);
    if !data_source_schema_equal(old_workspace, new_workspace, &old.id) {
        return Ok(None);
    }

    let mut changed = false;
    for (id, (parent, position, block)) in &new_blocks {
        let differs = match old_blocks.get(id) {
            Some((old_parent, old_position, old_block)) => {
                old_parent != parent
                    || old_position != position
                    || !structure_equivalent(old_block, block)
            }
            None => true,
        };
        if differs {
            set_structure(doc, block, parent.as_deref(), *position)?;
            changed = true;
        }
    }
    for id in old_blocks.keys() {
        if !new_blocks.contains_key(id) {
            remove_structure(doc, id);
            changed = true;
        }
    }

    for (key, property) in &new.properties {
        if old.properties.get(key) != Some(property) {
            set_property(doc, key, property)?;
            changed = true;
        }
    }
    for key in old.properties.keys() {
        if !new.properties.contains_key(key) {
            remove_property(doc, key);
            changed = true;
        }
    }

    let old_rows = attached_rows(old_workspace, &old.id);
    let new_rows = attached_rows(new_workspace, &new.id);
    for (key, (data_source_id, row)) in &new_rows {
        if old_rows.get(key) != Some(&(data_source_id.clone(), row.clone())) {
            set_row(doc, data_source_id, row)?;
            changed = true;
        }
    }
    for (data_source_id, row) in old_rows.values() {
        let key = (data_source_id.clone(), row.id.clone());
        if !new_rows.contains_key(&key) {
            remove_row(doc, data_source_id, &row.id);
            changed = true;
        }
    }

    if !changed {
        return Ok(None);
    }
    let txn = doc.transact();
    Ok(Some(txn.encode_diff_v1(&StateVector::default())))
}

#[cfg(any(feature = "desktop", feature = "android"))]
fn flatten_blocks(
    blocks: &[Block],
    parent: Option<&str>,
) -> BTreeMap<String, (Option<String>, u32, Block)> {
    let mut out = BTreeMap::new();
    for (position, block) in blocks.iter().enumerate() {
        let mut stored = block.clone();
        stored.children.clear();
        out.insert(
            block.id.clone(),
            (parent.map(str::to_string), position as u32, stored),
        );
        out.extend(flatten_blocks(&block.children, Some(&block.id)));
    }
    out
}

#[cfg(any(feature = "desktop", feature = "android"))]
fn structure_equivalent(left: &Block, right: &Block) -> bool {
    fn normalize(mut block: Block) -> Block {
        block.text.clear();
        block.rich_text.clear();
        block.children.clear();
        block.last_edited_time.clear();
        block.last_edited_by = None;
        block
    }
    normalize(left.clone()) == normalize(right.clone())
}

#[cfg(any(feature = "desktop", feature = "android"))]
fn page_meta_equal(left: &Page, right: &Page) -> bool {
    fn normalize(mut page: Page) -> Page {
        page.title.clear();
        page.blocks.clear();
        page.properties.clear();
        page.updated_at.clear();
        page
    }
    normalize(left.clone()) == normalize(right.clone())
}

#[cfg(any(feature = "desktop", feature = "android"))]
fn attached_rows(
    workspace: &Workspace,
    page_id: &str,
) -> BTreeMap<(String, String), (String, Page)> {
    let mut rows = BTreeMap::new();
    for data_source in &workspace.data_sources {
        let belongs = page_of_parent(workspace, &data_source.database_parent).as_deref()
            == Some(page_id)
            || page_of_parent(workspace, &data_source.parent).as_deref() == Some(page_id);
        if !belongs {
            continue;
        }
        for row in &data_source.rows {
            rows.insert(
                (data_source.id.clone(), row.id.clone()),
                (data_source.id.clone(), row.clone()),
            );
        }
    }
    rows
}

#[cfg(any(feature = "desktop", feature = "android"))]
fn data_source_schema_equal(left: &Workspace, right: &Workspace, page_id: &str) -> bool {
    fn schemas(workspace: &Workspace, page_id: &str) -> BTreeMap<String, DataSource> {
        workspace
            .data_sources
            .iter()
            .filter(|data_source| {
                page_of_parent(workspace, &data_source.database_parent).as_deref() == Some(page_id)
                    || page_of_parent(workspace, &data_source.parent).as_deref() == Some(page_id)
            })
            .map(|data_source| {
                let mut copy = data_source.clone();
                copy.rows.clear();
                (data_source.id.clone(), copy)
            })
            .collect()
    }
    schemas(left, page_id) == schemas(right, page_id)
}

fn seed_structure(
    map: &MapRef,
    txn: &mut TransactionMut<'_>,
    blocks: &[Block],
    parent_id: Option<&str>,
) -> Result<(), String> {
    for (position, block) in blocks.iter().enumerate() {
        let mut stored = block.clone();
        stored.children.clear();
        let entry = BlockStructure {
            parent_id: parent_id.map(str::to_string),
            position: position as u32,
            block: stored,
        };
        let json = serde_json::to_string(&entry).map_err(|error| error.to_string())?;
        map.insert(txn, block.id.clone(), json);
        seed_structure(map, txn, &block.children, Some(&block.id))?;
    }
    Ok(())
}

fn project_structure(map: &MapRef, txn: &yrs::Transaction<'_>) -> Result<Vec<Block>, String> {
    let mut levels: HashMap<Option<String>, Vec<(u32, Block)>> = HashMap::new();
    for (_, value) in map.iter(txn) {
        let json = value.to_string(txn);
        let entry: BlockStructure =
            serde_json::from_str(&json).map_err(|error| error.to_string())?;
        levels
            .entry(entry.parent_id)
            .or_default()
            .push((entry.position, entry.block));
    }
    let mut visited = HashSet::new();
    Ok(build_block_level(None, &mut levels, &mut visited))
}

fn build_block_level(
    parent: Option<&str>,
    levels: &mut HashMap<Option<String>, Vec<(u32, Block)>>,
    visited: &mut HashSet<String>,
) -> Vec<Block> {
    let mut level = levels
        .remove(&parent.map(str::to_string))
        .unwrap_or_default();
    level.sort_by_key(|(position, _)| *position);
    level
        .into_iter()
        .filter_map(|(_, mut block)| {
            if !visited.insert(block.id.clone()) {
                return None;
            }
            block.children = build_block_level(Some(&block.id), levels, visited);
            Some(block)
        })
        .collect()
}

fn page_of_parent(workspace: &Workspace, parent: &ParentDto) -> Option<String> {
    match parent {
        ParentDto::Page { page_id } => Some(page_id.clone()),
        ParentDto::Block { block_id } => workspace.page_id_for_block(block_id),
        ParentDto::Database { database_id } => workspace
            .database(database_id)
            .and_then(|database| page_of_parent(workspace, &database.parent)),
        ParentDto::DataSource { data_source_id } => {
            workspace
                .data_source(data_source_id)
                .and_then(|data_source| {
                    page_of_parent(workspace, &data_source.database_parent)
                        .or_else(|| page_of_parent(workspace, &data_source.parent))
                })
        }
        ParentDto::Workspace { .. } => None,
    }
}

fn seed_rows(
    workspace: &Workspace,
    page_id: &str,
    map: &MapRef,
    txn: &mut TransactionMut<'_>,
) -> Result<(), String> {
    for data_source in &workspace.data_sources {
        let belongs = page_of_parent(workspace, &data_source.database_parent).as_deref()
            == Some(page_id)
            || page_of_parent(workspace, &data_source.parent).as_deref() == Some(page_id);
        if !belongs {
            continue;
        }
        for row in &data_source.rows {
            let entry = RowRegister {
                data_source_id: data_source.id.clone(),
                page: row.clone(),
                deleted: false,
            };
            let json = serde_json::to_string(&entry).map_err(|error| error.to_string())?;
            map.insert(txn, format!("{}/{}", data_source.id, row.id), json);
        }
    }
    Ok(())
}

fn project_rows(map: &MapRef, txn: &yrs::Transaction<'_>) -> Result<Vec<RowRegister>, String> {
    let mut registers = Vec::new();
    for (_, value) in map.iter(txn) {
        let json = value.to_string(txn);
        registers.push(serde_json::from_str(&json).map_err(|error| error.to_string())?);
    }
    Ok(registers)
}

fn project_properties(
    map: &MapRef,
    txn: &yrs::Transaction<'_>,
) -> Result<BTreeMap<String, PageProperty>, String> {
    let mut properties = BTreeMap::new();
    for (key, value) in map.iter(txn) {
        let json = value.to_string(txn);
        let property = serde_json::from_str(&json).map_err(|error| error.to_string())?;
        properties.insert(key.to_string(), property);
    }
    Ok(properties)
}

fn apply_rows(workspace: &mut Workspace, registers: &[RowRegister]) {
    for register in registers {
        let Some(data_source) = workspace
            .data_sources
            .iter_mut()
            .find(|data_source| data_source.id == register.data_source_id)
        else {
            continue;
        };
        if register.deleted {
            data_source.rows.retain(|row| row.id != register.page.id);
            continue;
        }
        if let Some(row) = data_source
            .rows
            .iter_mut()
            .find(|row| row.id == register.page.id)
        {
            *row = register.page.clone();
        } else {
            data_source.rows.push(register.page.clone());
        }
    }
}
