//! In-memory editing projection for encrypted page payloads.

mod view;
pub(in crate::ui) use view::Intent;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{
    Arc,
    mpsc::{Receiver, TryRecvError},
};
use std::time::Duration;

use crate::app::DesktopApi;
use crate::client::{Client, ClientError};
use crate::collab::{Access, Member};
use crate::credential_store::CredentialStore;
use crate::e2ee::sharing::{
    MlsGroupState, MlsSharedPage, PermissionChange, SharedPageIssue, SharingSession,
};
use crate::i18n::ui_text;
use crate::model::{
    Block, BlockKind, DeviceRecord, EncryptedE2eePageInput, Page, decrypt_workspace_pages,
    derive_page_key, encrypt_page_content,
};

use crate::ui::app::IonOfNotesApp;

const SAVE_DELAY: f64 = 0.45;
const JOB_POLL: Duration = Duration::from_millis(30);
const SHARED_REFRESH: f64 = 6.0;

pub(in crate::ui) enum SaveIntent {
    Autosave,
    Manual,
    Flush,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EntryState {
    Current,
    Stale,
    RecoveryRequired,
    Conflict,
    Removed,
}

impl EntryState {
    fn from_issue(state: crate::e2ee::sharing::EncryptedPageState) -> Self {
        use crate::e2ee::sharing::EncryptedPageState;
        match state {
            EncryptedPageState::Available => Self::Current,
            EncryptedPageState::Unavailable => Self::Stale,
            EncryptedPageState::RecoveryRequired
            | EncryptedPageState::AwaitingEnrollment
            | EncryptedPageState::AwaitingRotation => Self::RecoveryRequired,
            EncryptedPageState::AccessRemoved => Self::Removed,
        }
    }

    fn editable(self) -> bool {
        !matches!(self, Self::Stale | Self::RecoveryRequired | Self::Removed)
    }
}

#[derive(Clone)]
struct Entry {
    /// Active local draft shown and edited in the desktop editor.
    page: Page,
    /// Last confirmed remote snapshot; drafts are detected by comparison.
    remote: Page,
    revision: u64,
    group: Option<MlsGroupState>,
    access: Access,
    state: EntryState,
}

impl Entry {
    fn private(page: Page, revision: u64) -> Self {
        Self {
            remote: page.clone(),
            page,
            revision,
            group: None,
            access: Access::Full,
            state: EntryState::Current,
        }
    }

    fn draft(page: Page) -> Self {
        Self {
            remote: Page::new("", "", ""),
            page,
            revision: 0,
            group: None,
            access: Access::Full,
            state: EntryState::Current,
        }
    }

    fn managed(page: Page, record: MlsSharedPage, member: &str) -> Self {
        let access = record
            .group
            .grants
            .get(member)
            .copied()
            .unwrap_or(Access::None);
        Self {
            remote: page.clone(),
            page,
            revision: record.page.revision,
            group: Some(record.group),
            access,
            state: EntryState::Current,
        }
    }

    fn editable(&self) -> bool {
        self.access.can_write() && self.page.editable() && self.state.editable()
    }

    fn merge_confirmed(&mut self, loaded: Self) {
        self.state = if self.state == EntryState::Conflict || self.remote != loaded.remote {
            EntryState::Conflict
        } else {
            loaded.state
        };
        self.remote = loaded.remote;
        self.revision = loaded.revision;
        self.group = loaded.group;
        self.access = loaded.access;
    }

    fn has_draft(&self) -> bool {
        self.page != self.remote
    }
}

enum Outcome {
    Loaded {
        cursor: u64,
        pages: Vec<Entry>,
        issues: Vec<SharedPageIssue>,
        members: Vec<Member>,
        devices: Vec<DeviceRecord>,
    },
    CatalogUnchanged {
        cursor: u64,
    },
    CatalogDelta {
        cursor: u64,
        entries: Vec<Entry>,
        removed_pages: Vec<String>,
        issues: Option<Vec<SharedPageIssue>>,
        members: Option<Vec<Member>>,
        devices: Option<Vec<DeviceRecord>>,
    },
    Saved(Entry),
    Recovered(Entry),
    SharingEnrollment {
        member_id: String,
        device: Result<(String, String), Failure>,
    },
}

enum Failure {
    Conflict,
    Message(String),
}

impl Failure {
    fn message(&self) -> String {
        match self {
            Self::Conflict => {
                ui_text("This encrypted page changed on another device. Your edits are still here.")
            }
            Self::Message(message) => message.clone(),
        }
    }

    fn save(error: ClientError) -> Self {
        match error {
            ClientError::Api(error) if error.status == 409 => Self::Conflict,
            error => Self::Message(error.to_string()),
        }
    }

    fn sharing(error: Box<dyn std::error::Error + Send + Sync>) -> Self {
        match error.downcast::<ClientError>() {
            Ok(error) => Self::save(*error),
            Err(error) => {
                if error
                    .downcast_ref::<crate::e2ee::sharing::MlsSaveConflict>()
                    .is_some()
                {
                    Self::Conflict
                } else {
                    Self::Message(error.to_string())
                }
            }
        }
    }
}

struct Job {
    receiver: Receiver<Result<Outcome, Failure>>,
    writes: bool,
    generation: u64,
}

#[derive(Default)]
pub(in crate::ui) struct Editor {
    pages: Option<Vec<Entry>>,
    selected: usize,
    dirty_since: Option<f64>,
    edit_generation: u64,
    job: Option<Job>,
    error: Option<Failure>,
    next_refresh: f64,
    catalog_cursor: Option<u64>,
    issues: Vec<SharedPageIssue>,
    members: Vec<Member>,
    devices: Vec<DeviceRecord>,
    access_open: bool,
    recipient: Option<String>,
    access: Option<Access>,
    conflict_compare: bool,
    confirm_reload: bool,
    conflict_cache: RefCell<Option<CachedConflictComparison>>,
    /// Plaintext fingerprints already durably persisted as encrypted drafts.
    persisted_conflict_drafts: HashMap<String, Page>,
    /// Durable pending "save draft as new page" transitions keyed by original
    /// page id (R33-03, specs 0845/0846).
    pending_conflict_copies: HashMap<String, PendingConflictCopyState>,
    /// Event-driven private draft lookup results (R33-09, spec 0850).
    draft_lookup: HashMap<String, DraftLookupState>,
    copy_index_checked: bool,
    /// Shared recovery/edit lifecycle controller (spec 0830).
    editing_cycle: crate::model::EditingCycle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DraftLookupState {
    Restored,
    Absent,
    Failed,
}

#[derive(Clone)]
struct PendingConflictCopyState {
    operation_id: String,
    copy_page_id: String,
    remote_revision: u64,
    original_draft: Page,
    copy_draft: Page,
    persisted: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct ConflictComparisonKey {
    selected: usize,
    page_id: String,
    edit_generation: u64,
    revision: u64,
}

struct CachedConflictComparison {
    key: ConflictComparisonKey,
    comparison: Rc<ConflictComparison>,
}

impl Editor {
    pub(in crate::ui) fn accessibility_projection(
        &self,
        unlocked: bool,
        shared_access: bool,
        verified: bool,
    ) -> EncryptedEditorAccessibility {
        let page_list = self
            .pages
            .as_ref()
            .map(|pages| {
                pages
                    .iter()
                    .map(|entry| {
                        let title = if entry.page.title.trim().is_empty() {
                            crate::i18n::t("untitled")
                        } else {
                            entry.page.title.clone()
                        };
                        (entry.page.id.clone(), title)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let selected = self
            .pages
            .as_ref()
            .and_then(|pages| pages.get(self.selected))
            .map(|entry| {
                let stale_devices = entry
                    .group
                    .as_ref()
                    .map(|group| {
                        group
                            .devices
                            .iter()
                            .filter(|id| {
                                !self.devices.iter().any(|device| {
                                    device.device_id == **id
                                        && device.is_trusted()
                                        && self
                                            .members
                                            .iter()
                                            .any(|member| member.id == device.member_id)
                                })
                            })
                            .map(|id| {
                                let label = self
                                    .devices
                                    .iter()
                                    .find(|device| device.device_id == *id)
                                    .map_or(id.as_str(), |device| device.label.as_str())
                                    .to_string();
                                (id.clone(), label)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                EncryptedAccessibilityPage {
                    id: entry.page.id.clone(),
                    title: entry.page.title.clone(),
                    blocks: entry
                        .page
                        .blocks
                        .iter()
                        .map(|block| EncryptedAccessibilityBlock {
                            id: block.id.clone(),
                            kind: block.kind,
                            text: block.plain_text(),
                            editable: entry.editable() && block.supports_plain_text_editing(),
                        })
                        .collect(),
                    editable: entry.editable(),
                    access: entry.access,
                    stale_devices,
                }
            });
        let selected_state = self
            .pages
            .as_ref()
            .and_then(|pages| pages.get(self.selected))
            .map(|entry| entry.state);
        let error = self.error();
        let status = if let Some(error) = &error {
            error.clone()
        } else if let Some(state) = selected_state
            && state != EntryState::Current
        {
            match state {
                EntryState::Conflict => ui_text(
                    "This encrypted page changed on another device. Your edits are still here.",
                ),
                _ => ui_text("Showing the last available version of this encrypted page."),
            }
        } else if self.pending_write() {
            ui_text("Saving encrypted page")
        } else if self.dirty() {
            ui_text("Unsaved encrypted changes")
        } else if self.job.is_some() {
            ui_text("Updating encrypted pages")
        } else {
            ui_text("All encrypted changes saved")
        };
        let conflict_comparison = if self.conflict_compare {
            self.conflict_comparison()
        } else {
            None
        };
        EncryptedEditorAccessibility {
            unlocked,
            shared_access,
            verified,
            page_list,
            selected,
            issues: self.issues.clone(),
            status,
            dirty: self.dirty(),
            conflict: self.has_conflict() && self.job.is_none(),
            conflict_compare: self.conflict_compare,
            conflict_comparison,
            confirm_reload: self.confirm_reload,
            can_save_as_copy: self.can_save_as_private_copy(unlocked),
            can_save: self.can_save(),
            job_active: self.job.is_some(),
        }
    }

    pub(in crate::ui) fn select_accessibility_page(&mut self, page_id: &str) -> bool {
        let Some(index) = self
            .pages
            .as_ref()
            .and_then(|pages| pages.iter().position(|entry| entry.page.id == page_id))
        else {
            return false;
        };
        if self.selected != index {
            if self.dirty() || self.job.is_some() {
                return false;
            }
            self.selected = index;
            self.recipient = None;
            self.access_open = false;
            self.invalidate_conflict_comparison();
        }
        true
    }

    pub(in crate::ui) fn new_accessibility_page(&mut self, now: f64) -> bool {
        if self.dirty() || self.job.is_some() {
            return false;
        }
        let Some(pages) = &mut self.pages else {
            return false;
        };
        let page = Page::new(uuid::Uuid::new_v4().to_string(), "", "");
        self.selected = pages.len();
        pages.push(Entry::draft(page));
        self.editing_cycle.observe_draft(true);
        self.dirty_since = Some(now);
        self.edit_generation = self.edit_generation.wrapping_add(1);
        self.invalidate_conflict_comparison();
        true
    }

    pub(in crate::ui) fn append_accessibility_block(&mut self, page_id: &str, now: f64) -> bool {
        let Some(entry) = self.entry().filter(|entry| entry.page.id == page_id) else {
            return false;
        };
        if !entry.editable() {
            return false;
        }
        entry.page.blocks.push(Block::new(
            uuid::Uuid::new_v4().to_string(),
            BlockKind::Paragraph,
            "",
        ));
        self.editing_cycle.observe_draft(true);
        self.dirty_since = Some(now);
        self.edit_generation = self.edit_generation.wrapping_add(1);
        self.invalidate_conflict_comparison();
        true
    }

    pub(in crate::ui) fn set_accessibility_text(
        &mut self,
        page_id: &str,
        block_id: Option<&str>,
        text: &str,
        now: f64,
    ) -> bool {
        let Some(entry) = self.entry().filter(|entry| entry.page.id == page_id) else {
            return false;
        };
        if !entry.editable() {
            return false;
        }
        let changed = match block_id {
            None => {
                if entry.page.title == text {
                    false
                } else {
                    entry.page.title = text.to_string();
                    true
                }
            }
            Some(block_id) => {
                let Some(block) = entry
                    .page
                    .blocks
                    .iter_mut()
                    .find(|block| block.id == block_id)
                else {
                    return false;
                };
                if !block.supports_plain_text_editing() {
                    return false;
                }
                if block.plain_text() == text {
                    false
                } else {
                    if let Some(span) = block.rich_text.first_mut() {
                        span.set_plain_text(text);
                        block.text = text.to_string();
                    } else {
                        block.apply_plain_text(text.to_string());
                    }
                    true
                }
            }
        };
        if changed {
            self.editing_cycle.observe_draft(true);
            self.dirty_since = Some(now);
            self.edit_generation = self.edit_generation.wrapping_add(1);
            self.invalidate_conflict_comparison();
            if !matches!(self.error, Some(Failure::Conflict)) {
                self.error = None;
            }
        }
        changed
    }

    /// Conflict drafts that require durable encrypted persistence (spec 0829);
    /// includes original drafts held while a save-as-copy transition is pending
    /// (specs 0845/0846).
    pub(in crate::ui) fn conflict_drafts_to_persist(&self) -> Vec<(String, u64, Page)> {
        let mut drafts = self
            .pages
            .as_ref()
            .map(|pages| {
                pages
                    .iter()
                    .filter(|entry| entry.state == EntryState::Conflict && entry.has_draft())
                    .map(|entry| (entry.page.id.clone(), entry.revision, entry.page.clone()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for (original_id, copy) in &self.pending_conflict_copies {
            if !drafts.iter().any(|(id, _, _)| id == original_id) {
                drafts.push((
                    original_id.clone(),
                    copy.remote_revision,
                    copy.original_draft.clone(),
                ));
            }
        }
        drafts
    }

    fn pending_copy_committed(&self, copy_page_id: &str) -> bool {
        self.pages.as_ref().is_some_and(|pages| {
            pages
                .iter()
                .any(|entry| entry.page.id == copy_page_id && entry.revision > 0)
        })
    }

    fn restore_pending_conflict_copy(&mut self, pending: crate::e2ee::PendingConflictCopy) -> bool {
        if self.pending_copy_committed(&pending.copy_page_id) {
            return false;
        }
        let original_id = pending.original_page_id.clone();
        let copy_id = pending.copy_page_id.clone();
        let state = PendingConflictCopyState {
            operation_id: pending.operation_id,
            copy_page_id: copy_id.clone(),
            remote_revision: pending.remote_revision,
            original_draft: pending.original_draft,
            copy_draft: pending.copy_draft.clone(),
            persisted: true,
        };
        self.pending_conflict_copies.insert(original_id, state);
        let copy_exists = self
            .pages
            .as_ref()
            .is_some_and(|pages| pages.iter().any(|entry| entry.page.id == copy_id));
        if !copy_exists {
            let Some(pages) = self.pages.as_mut() else {
                self.pending_conflict_copies
                    .remove(&pending.original_page_id);
                return false;
            };
            pages.push(Entry::draft(pending.copy_draft));
            self.selected = pages.len() - 1;
        }
        self.editing_cycle.observe_draft(true);
        self.dirty_since.get_or_insert(0.0);
        self.edit_generation = self.edit_generation.wrapping_add(1);
        self.invalidate_conflict_comparison();
        true
    }

    /// Clear event-driven draft lookup state on unlock/refresh/reconnect so
    /// each lifecycle event checks private storage once, not every frame.
    pub(in crate::ui) fn invalidate_draft_lifecycle(&mut self) {
        self.draft_lookup.clear();
        self.copy_index_checked = false;
    }

    pub(in crate::ui) fn persisted_conflict_draft(&self, page_id: &str) -> Option<&Page> {
        self.persisted_conflict_drafts.get(page_id)
    }

    pub(in crate::ui) fn persisted_conflict_draft_ids(&self) -> Vec<String> {
        self.persisted_conflict_drafts.keys().cloned().collect()
    }

    pub(in crate::ui) fn mark_conflict_draft_persisted(&mut self, page_id: &str, page: Page) {
        self.persisted_conflict_drafts
            .insert(page_id.to_string(), page);
    }

    pub(in crate::ui) fn forget_conflict_draft_persisted(&mut self, page_id: &str) {
        self.persisted_conflict_drafts.remove(page_id);
    }

    /// Restore a decrypted draft over an entry that has no in-memory draft.
    pub(in crate::ui) fn restore_persisted_conflict_draft(
        &mut self,
        page_id: &str,
        draft: Page,
    ) -> bool {
        let Some(entry) = self
            .pages
            .as_mut()
            .and_then(|pages| pages.iter_mut().find(|entry| entry.page.id == page_id))
        else {
            return false;
        };
        if entry.has_draft() || entry.revision == 0 || entry.state == EntryState::Removed {
            return false;
        }
        if draft == entry.remote {
            return false;
        }
        entry.page = draft;
        entry.state = EntryState::Conflict;
        self.editing_cycle.record_conflicts(1);
        self.dirty_since.get_or_insert(0.0);
        self.edit_generation = self.edit_generation.wrapping_add(1);
        self.invalidate_conflict_comparison();
        true
    }

    pub(in crate::ui) fn encrypted_page_ids_eligible_for_draft_restore(&self) -> Vec<String> {
        self.pages
            .as_ref()
            .map(|pages| {
                pages
                    .iter()
                    .filter(|entry| {
                        !entry.has_draft()
                            && entry.revision > 0
                            && entry.state == EntryState::Current
                            && !self.pending_conflict_copies.contains_key(&entry.page.id)
                            && !self.draft_lookup.contains_key(&entry.page.id)
                    })
                    .map(|entry| entry.page.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(in crate::ui) fn dirty(&self) -> bool {
        self.dirty_since.is_some()
    }

    pub(in crate::ui) fn pending_write(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.writes)
    }

    fn selected_entry(&self) -> Option<&Entry> {
        self.pages.as_ref()?.get(self.selected)
    }

    pub(in crate::ui) fn has_conflict(&self) -> bool {
        self.selected_entry()
            .is_some_and(|entry| entry.state == EntryState::Conflict)
            || matches!(self.error, Some(Failure::Conflict))
    }

    /// Invalidate cached decrypted conflict comparison content (spec 0746).
    pub(in crate::ui) fn invalidate_conflict_comparison(&self) {
        self.conflict_cache.borrow_mut().take();
    }

    /// One cached linear comparison projection shared by the graphical preview
    /// and the accessible conflict panel (specs 0738 and 0746).
    pub(in crate::ui) fn conflict_comparison(&self) -> Option<Rc<ConflictComparison>> {
        let entry = self.selected_entry()?;
        if !self.has_conflict() {
            return None;
        }
        let key = ConflictComparisonKey {
            selected: self.selected,
            page_id: entry.page.id.clone(),
            edit_generation: self.edit_generation,
            revision: entry.revision,
        };
        if let Some(cached) = self.conflict_cache.borrow().as_ref()
            && cached.key == key
        {
            return Some(Rc::clone(&cached.comparison));
        }
        let title = |page: &Page| {
            if page.title.trim().is_empty() {
                crate::i18n::t("untitled")
            } else {
                page.title.clone()
            }
        };
        let local_blocks = entry
            .page
            .blocks
            .iter()
            .map(|block| block.plain_text())
            .collect::<Vec<_>>();
        let remote_blocks = entry
            .remote
            .blocks
            .iter()
            .map(|block| block.plain_text())
            .collect::<Vec<_>>();
        let remote_by_id: HashMap<&str, usize> = entry
            .remote
            .blocks
            .iter()
            .enumerate()
            .map(|(index, block)| (block.id.as_str(), index))
            .collect();
        let local_ids: HashSet<&str> = entry
            .page
            .blocks
            .iter()
            .map(|block| block.id.as_str())
            .collect();
        let mut changed_blocks = Vec::new();
        for (block, local) in entry.page.blocks.iter().zip(&local_blocks) {
            let remote = remote_by_id
                .get(block.id.as_str())
                .map(|index| remote_blocks[*index].clone());
            if remote.as_deref() != Some(local.as_str()) {
                changed_blocks.push(ConflictBlockDifference {
                    block_id: block.id.clone(),
                    kind: block.kind,
                    local: Some(local.clone()),
                    remote,
                });
            }
        }
        for (index, block) in entry.remote.blocks.iter().enumerate() {
            if !local_ids.contains(block.id.as_str()) {
                changed_blocks.push(ConflictBlockDifference {
                    block_id: block.id.clone(),
                    kind: block.kind,
                    local: None,
                    remote: Some(remote_blocks[index].clone()),
                });
            }
        }
        let comparison = Rc::new(ConflictComparison {
            local_title: title(&entry.page),
            remote_title: title(&entry.remote),
            local_blocks,
            remote_blocks,
            changed_blocks,
        });
        *self.conflict_cache.borrow_mut() = Some(CachedConflictComparison {
            key,
            comparison: Rc::clone(&comparison),
        });
        Some(comparison)
    }

    pub(in crate::ui) fn can_save(&self) -> bool {
        self.dirty()
            && self.job.is_none()
            && !self.has_conflict()
            && self.selected_entry().is_some_and(Entry::editable)
    }

    pub(in crate::ui) fn save_blocker(&self) -> Option<String> {
        if self.has_conflict() {
            return Some(Failure::Conflict.message());
        }
        self.selected_entry()
            .filter(|entry| !entry.editable())
            .map(|_| ui_text("Read-only encrypted access"))
    }

    pub(in crate::ui) fn error(&self) -> Option<String> {
        if self.has_conflict() {
            return Some(Failure::Conflict.message());
        }
        self.error.as_ref().map(Failure::message)
    }

    fn entry(&mut self) -> Option<&mut Entry> {
        self.pages.as_mut()?.get_mut(self.selected)
    }

    pub(in crate::ui) fn can_save_as_private_copy(&self, unlocked: bool) -> bool {
        unlocked
            && self.job.is_none()
            && self.has_conflict()
            && self.selected_entry().is_some_and(Entry::has_draft)
    }

    pub(in crate::ui) fn save_conflict_draft_as_new_page(
        &mut self,
        now: f64,
        unlocked: bool,
    ) -> bool {
        if !self.can_save_as_private_copy(unlocked) {
            return false;
        }
        let Some(entry) = self.entry() else {
            return false;
        };
        let original_id = entry.page.id.clone();
        let original_draft = entry.page.clone();
        let remote_revision = entry.revision;
        let mut copy = entry.page.clone();
        copy.id = uuid::Uuid::new_v4().to_string();
        let copy_page_id = copy.id.clone();
        let pending = PendingConflictCopyState {
            operation_id: uuid::Uuid::new_v4().to_string(),
            copy_page_id,
            remote_revision,
            original_draft,
            copy_draft: copy.clone(),
            persisted: false,
        };
        entry.page = entry.remote.clone();
        entry.state = EntryState::Current;
        self.pending_conflict_copies.insert(original_id, pending);
        let Some(pages) = self.pages.as_mut() else {
            return false;
        };
        let index = pages.len();
        pages.push(Entry::draft(copy));
        self.selected = index;
        self.editing_cycle.resolve_conflicts(true);
        self.editing_cycle.observe_draft(true);
        self.dirty_since = Some(now);
        self.edit_generation = self.edit_generation.wrapping_add(1);
        self.error = None;
        self.conflict_compare = false;
        self.confirm_reload = false;
        self.invalidate_conflict_comparison();
        true
    }

    pub(in crate::ui) fn toggle_conflict_compare(&mut self) -> bool {
        if self.job.is_some() || !self.has_conflict() {
            return false;
        }
        self.conflict_compare = !self.conflict_compare;
        if !self.conflict_compare {
            self.invalidate_conflict_comparison();
        }
        true
    }

    pub(in crate::ui) fn request_reload_conflict_remote_version(&mut self) -> bool {
        if self.job.is_some() || !self.has_conflict() || self.confirm_reload {
            return false;
        }
        self.confirm_reload = true;
        true
    }

    pub(in crate::ui) fn confirm_reload_conflict_remote_version(&mut self) -> bool {
        if self.job.is_some() || !self.has_conflict() || !self.confirm_reload {
            return false;
        }
        let Some(entry) = self.entry() else {
            return false;
        };
        entry.page = entry.remote.clone();
        entry.state = EntryState::Current;
        self.editing_cycle.resolve_conflicts(false);
        self.error = None;
        self.dirty_since = None;
        self.conflict_compare = false;
        self.confirm_reload = false;
        self.invalidate_conflict_comparison();
        true
    }

    /// Shared conflict-policy entry point for the encrypted editor: preserve
    /// the draft as a new encrypted page or reload the remote version through
    /// explicit confirmation (spec 0810).
    pub(in crate::ui) fn apply_conflict_resolution(
        &mut self,
        resolution: crate::model::ConflictResolution,
        now: f64,
        unlocked: bool,
    ) -> bool {
        match resolution {
            crate::model::ConflictResolution::SaveAsCopy
            | crate::model::ConflictResolution::KeepLocal => {
                self.save_conflict_draft_as_new_page(now, unlocked)
            }
            crate::model::ConflictResolution::KeepRemote => {
                if self.confirm_reload {
                    self.confirm_reload_conflict_remote_version()
                } else {
                    self.request_reload_conflict_remote_version()
                }
            }
        }
    }

    pub(in crate::ui) fn cancel_reload_conflict_remote_version(&mut self) -> bool {
        if !self.confirm_reload {
            return false;
        }
        self.confirm_reload = false;
        true
    }
}

pub(in crate::ui) struct ConflictBlockDifference {
    pub block_id: String,
    pub kind: BlockKind,
    pub local: Option<String>,
    pub remote: Option<String>,
}

pub(in crate::ui) struct ConflictComparison {
    pub local_title: String,
    pub remote_title: String,
    pub local_blocks: Vec<String>,
    pub remote_blocks: Vec<String>,
    pub changed_blocks: Vec<ConflictBlockDifference>,
}

pub(in crate::ui) struct EncryptedAccessibilityBlock {
    pub id: String,
    pub kind: BlockKind,
    pub text: String,
    pub editable: bool,
}

pub(in crate::ui) struct EncryptedAccessibilityPage {
    pub id: String,
    pub title: String,
    pub blocks: Vec<EncryptedAccessibilityBlock>,
    pub editable: bool,
    pub access: Access,
    pub stale_devices: Vec<(String, String)>,
}

pub(in crate::ui) struct EncryptedEditorAccessibility {
    pub unlocked: bool,
    pub shared_access: bool,
    pub verified: bool,
    pub page_list: Vec<(String, String)>,
    pub selected: Option<EncryptedAccessibilityPage>,
    pub issues: Vec<SharedPageIssue>,
    pub status: String,
    pub dirty: bool,
    pub conflict: bool,
    pub conflict_compare: bool,
    pub conflict_comparison: Option<Rc<ConflictComparison>>,
    pub confirm_reload: bool,
    pub can_save_as_copy: bool,
    pub can_save: bool,
    pub job_active: bool,
}

struct SessionInputs {
    store: Arc<dyn CredentialStore>,
    workspace: String,
    member: String,
}

impl SessionInputs {
    fn new(app: &IonOfNotesApp) -> Self {
        Self {
            store: app.e2ee_store.clone(),
            workspace: app.workspace.settings.id.clone(),
            member: app.current_member_id(),
        }
    }

    fn sharing<'a>(&'a self, client: &'a mut Client<DesktopApi>) -> SharingSession<'a, DesktopApi> {
        SharingSession::new(client, self.store.as_ref(), &self.workspace, &self.member)
    }
}

fn load_full_catalog(
    client: &mut Client<DesktopApi>,
    input: &SessionInputs,
    shared: bool,
    key: Option<String>,
) -> Result<Outcome, Failure> {
    for attempt in 0..2 {
        let snapshot = client.encrypted_catalog_snapshot().map_err(Failure::save)?;
        let cursor = snapshot.cursor;
        let mut pages = Vec::new();
        let mut issues = Vec::new();
        if let Some(key) = &key {
            let records = snapshot.pages;
            let decrypted = decrypt_workspace_pages(key, &input.workspace, &records)
                .map_err(|_| Failure::Message(ui_text("Could not decrypt the workspace pages.")))?;
            pages.extend(
                decrypted
                    .into_iter()
                    .zip(records)
                    .map(|(page, record)| Entry::private(page, record.revision)),
            );
        }
        let (members, devices, catalog_stale) = if shared {
            let sharing = input
                .sharing(client)
                .refresh_from_parts(
                    snapshot.devices,
                    snapshot.mls_packages,
                    snapshot.shared_pages,
                    snapshot.members,
                )
                .map_err(Failure::sharing)?;
            pages.extend(
                sharing
                    .pages
                    .into_iter()
                    .map(|record| Entry::managed(record.page, record.shared, &input.member)),
            );
            issues = sharing.issues;
            (sharing.members, sharing.devices, sharing.catalog_stale)
        } else {
            (Vec::new(), Vec::new(), false)
        };
        if catalog_stale {
            if attempt == 0 {
                continue;
            }
            return Err(Failure::Message(ui_text(
                "Encrypted pages changed while recovering a pending save.",
            )));
        }
        pages.sort_by(|left, right| {
            (&left.page.title, &left.page.id).cmp(&(&right.page.title, &right.page.id))
        });
        return Ok(Outcome::Loaded {
            cursor,
            pages,
            issues,
            members,
            devices,
        });
    }
    Err(Failure::Message(ui_text(
        "Encrypted pages changed while recovering a pending save.",
    )))
}

impl IonOfNotesApp {
    pub(in crate::ui) fn encrypted_pages_verified(&self) -> bool {
        self.e2ee.device_id.is_none() || self.e2ee.device_trusted
    }

    pub(in crate::ui) fn poll_encrypted_editor(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.e2ee.editor.job else {
            return;
        };
        let generation = job.generation;
        match job.receiver.try_recv() {
            Ok(result) => self.complete_editor_job(result, generation),
            Err(TryRecvError::Empty) => ctx.request_repaint_after(JOB_POLL),
            Err(TryRecvError::Disconnected) => {
                self.complete_editor_job(
                    Err(Failure::Message(ui_text(
                        "Encrypted page operation stopped.",
                    ))),
                    generation,
                );
            }
        }
    }

    pub(in crate::ui) fn refresh_encrypted_pages(&mut self, now: f64, explicit: bool) {
        if explicit {
            self.e2ee.editor.invalidate_draft_lifecycle();
        }
        let shared = self.e2ee.device_id.is_some()
            && self.e2ee.device_trusted
            && (self.e2ee.shared_access || self.e2ee.unlocked());
        let key = self.e2ee.content_key.clone();
        let editor = &mut self.e2ee.editor;
        let scheduled = shared && self.remote.is_remote() && now >= editor.next_refresh;
        if editor.dirty()
            || editor.job.is_some()
            || (!explicit && (editor.error.is_some() || (editor.pages.is_some() && !scheduled)))
            || !self.encrypted_pages_verified()
            || (!shared && key.is_none())
        {
            return;
        }
        self.e2ee.editor.next_refresh = now + SHARED_REFRESH;
        let cursor = self.e2ee.editor.catalog_cursor;
        if !explicit && let Some(cursor) = cursor {
            self.start_incremental_catalog_job(cursor, shared, key);
        } else {
            self.start_catalog_job(shared, key);
        }
    }

    fn refresh_encrypted_pages_after_conflict(&mut self) {
        let shared = self.e2ee.device_id.is_some()
            && self.e2ee.device_trusted
            && (self.e2ee.shared_access || self.e2ee.unlocked());
        let key = self.e2ee.content_key.clone();
        if self.e2ee.editor.job.is_some()
            || !self.e2ee.editor.dirty()
            || !self.e2ee.editor.has_conflict()
            || !self.encrypted_pages_verified()
            || (!shared && key.is_none())
        {
            return;
        }
        self.start_catalog_job(shared, key);
    }

    fn start_catalog_job(&mut self, shared: bool, key: Option<String>) {
        let input = SessionInputs::new(self);
        let generation = self.e2ee.editor.edit_generation;
        self.run_editor_job(false, generation, move |client| {
            load_full_catalog(client, &input, shared, key)
        });
    }

    fn start_incremental_catalog_job(&mut self, since: u64, shared: bool, key: Option<String>) {
        let input = SessionInputs::new(self);
        let generation = self.e2ee.editor.edit_generation;
        self.run_editor_job(false, generation, move |client| {
            let reload_key = key.clone();
            let delta = client
                .encrypted_catalog_delta(since)
                .map_err(Failure::save)?;
            if delta.reset_required || (!shared && !delta.mls_pages.is_empty()) {
                return load_full_catalog(client, &input, shared, key);
            }
            if delta.changed_pages.is_empty()
                && delta.mls_pages.is_empty()
                && delta.removed_pages.is_empty()
            {
                return Ok(Outcome::CatalogUnchanged {
                    cursor: delta.cursor,
                });
            }
            let mut entries = Vec::new();
            if !delta.changed_pages.is_empty() {
                let key = key.ok_or_else(|| {
                    Failure::Message(ui_text("Unlock this workspace to open encrypted pages."))
                })?;
                let records = delta.changed_pages;
                let decrypted =
                    decrypt_workspace_pages(&key, &input.workspace, &records).map_err(|_| {
                        Failure::Message(ui_text("Could not decrypt the workspace pages."))
                    })?;
                entries.extend(
                    decrypted
                        .into_iter()
                        .zip(records)
                        .map(|(page, record)| Entry::private(page, record.revision)),
                );
            }
            let mut issues = None;
            let mut members = None;
            let mut devices = None;
            let mut catalog_stale = false;
            if shared && !delta.mls_pages.is_empty() {
                let sharing = input
                    .sharing(client)
                    .refresh_changed(delta.mls_pages)
                    .map_err(Failure::sharing)?;
                catalog_stale = sharing.catalog_stale;
                entries.extend(
                    sharing
                        .pages
                        .into_iter()
                        .map(|record| Entry::managed(record.page, record.shared, &input.member)),
                );
                issues = Some(sharing.issues);
                members = Some(sharing.members);
                devices = Some(sharing.devices);
            }
            if catalog_stale {
                return load_full_catalog(client, &input, shared, reload_key);
            }
            Ok(Outcome::CatalogDelta {
                cursor: delta.cursor,
                entries,
                removed_pages: delta.removed_pages,
                issues,
                members,
                devices,
            })
        });
    }

    pub(in crate::ui) fn apply_encrypted_editor_intent(
        &mut self,
        intent: Intent,
        ctx: &egui::Context,
    ) {
        match intent {
            Intent::Enable => {
                let mut input = SessionInputs::new(self);
                let remote = self.remote.is_remote();
                let generation = self.e2ee.editor.edit_generation;
                self.run_editor_job(true, generation, move |client| {
                    if remote {
                        input.member = client.account_profile().map_err(Failure::save)?.user_id;
                    }
                    let device = input
                        .sharing(client)
                        .enable()
                        .map(|record| (record.device_id, record.signing_key))
                        .map_err(Failure::sharing);
                    Ok(Outcome::SharingEnrollment {
                        member_id: input.member,
                        device,
                    })
                });
            }
            Intent::Permission(change) => self.update_encrypted_permission(change),
            Intent::RecoverDevice { page_id, device_id } => {
                if !self.encrypted_pages_verified()
                    || self.e2ee.editor.job.is_some()
                    || self.e2ee.editor.dirty()
                    || self.e2ee.editor.error.is_some()
                {
                    return;
                }
                let input = SessionInputs::new(self);
                let generation = self.e2ee.editor.edit_generation;
                self.run_editor_job(true, generation, move |client| {
                    let (page, saved) = input
                        .sharing(client)
                        .recover_device_page(&page_id, &device_id)
                        .map_err(Failure::sharing)?;
                    Ok(Outcome::Recovered(Entry::managed(
                        page,
                        saved,
                        &input.member,
                    )))
                });
            }
            Intent::Refresh => self.refresh_encrypted_pages(ctx.input(|input| input.time), true),
            Intent::Save => self.save_encrypted_editor(ctx, SaveIntent::Manual),
            Intent::None => self.save_encrypted_editor(ctx, SaveIntent::Autosave),
        }
        self.confirm_encrypted_conflict_copies();
        self.restore_encrypted_conflict_copies();
        self.restore_encrypted_conflict_drafts();
        self.persist_encrypted_conflict_copies();
        self.persist_encrypted_conflict_drafts();
        if self.e2ee.editor.job.is_some() {
            ctx.request_repaint_after(JOB_POLL);
        }
    }

    /// Resolve the local encryption key for conflict draft/copy persistence:
    /// workspace content key for owners, device-local draft key for MLS
    /// shared-access recipients without the workspace key (spec 0847).
    fn encrypted_draft_storage_key(&mut self) -> Option<String> {
        if let Some(key) = self.e2ee.content_key.clone() {
            return Some(key);
        }
        if let Some(key) = &self.e2ee.local_draft_key {
            return Some(key.clone());
        }
        let device_id = self.e2ee.device_id.clone()?;
        let workspace_id = self.workspace.settings.id.clone();
        let member_id = self.current_member_id();
        match crate::e2ee::load_or_create_local_draft_key(
            self.e2ee_store.as_ref(),
            &workspace_id,
            &member_id,
            &device_id,
        ) {
            Ok(key) => {
                self.e2ee.local_draft_key = Some(key.clone());
                Some(key)
            }
            Err(error) => {
                tracing::warn!(%error, "failed to load local encrypted draft key");
                None
            }
        }
    }

    fn confirm_encrypted_conflict_copies(&mut self) {
        let workspace_id = self.workspace.settings.id.clone();
        let member_id = self.current_member_id();
        let committed: Vec<String> = self
            .e2ee
            .editor
            .pending_conflict_copies
            .iter()
            .filter(|(_, copy)| self.e2ee.editor.pending_copy_committed(&copy.copy_page_id))
            .map(|(original, _)| original.clone())
            .collect();
        for original_id in committed {
            match crate::e2ee::delete_conflict_copy_pending(
                self.e2ee_store.as_ref(),
                &workspace_id,
                &member_id,
                &original_id,
            ) {
                Ok(()) => {
                    self.e2ee
                        .editor
                        .pending_conflict_copies
                        .remove(&original_id);
                    if let Err(error) = crate::e2ee::delete_conflict_draft(
                        self.e2ee_store.as_ref(),
                        &workspace_id,
                        &member_id,
                        &original_id,
                    ) {
                        tracing::warn!(%error, original_id, "failed to remove original conflict draft after copy commit");
                    } else {
                        self.e2ee
                            .editor
                            .forget_conflict_draft_persisted(&original_id);
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        %error,
                        original_id,
                        "failed to remove committed encrypted conflict copy record; will retry"
                    );
                }
            }
        }
    }

    fn persist_encrypted_conflict_copies(&mut self) {
        let Some(key) = self.encrypted_draft_storage_key() else {
            return;
        };
        let workspace_id = self.workspace.settings.id.clone();
        let member_id = self.current_member_id();
        let pending: Vec<(String, String, String, u64, Page, Page)> = self
            .e2ee
            .editor
            .pending_conflict_copies
            .iter()
            .filter(|(_, copy)| !copy.persisted)
            .map(|(original_id, copy)| {
                (
                    original_id.clone(),
                    copy.operation_id.clone(),
                    copy.copy_page_id.clone(),
                    copy.remote_revision,
                    copy.original_draft.clone(),
                    copy.copy_draft.clone(),
                )
            })
            .collect();
        for (
            original_id,
            operation_id,
            copy_page_id,
            remote_revision,
            original_draft,
            copy_draft,
        ) in pending
        {
            match crate::e2ee::store_conflict_copy_pending(
                self.e2ee_store.as_ref(),
                &key,
                &workspace_id,
                &member_id,
                &operation_id,
                &original_id,
                &original_draft,
                &copy_draft,
                remote_revision,
            ) {
                Ok(()) => {
                    if let Some(copy) = self
                        .e2ee
                        .editor
                        .pending_conflict_copies
                        .get_mut(&original_id)
                        && copy.copy_page_id == copy_page_id
                    {
                        copy.persisted = true;
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, original_id, "failed to persist pending encrypted conflict copy");
                }
            }
        }
    }

    fn restore_encrypted_conflict_copies(&mut self) {
        if self.e2ee.editor.copy_index_checked || self.e2ee.editor.pages.is_none() {
            return;
        }
        let Some(key) = self.encrypted_draft_storage_key() else {
            return;
        };
        let workspace_id = self.workspace.settings.id.clone();
        let member_id = self.current_member_id();
        let ids = match crate::e2ee::list_conflict_copies_pending(
            self.e2ee_store.as_ref(),
            &workspace_id,
            &member_id,
        ) {
            Ok(ids) => ids,
            Err(error) => {
                tracing::warn!(%error, "failed to list encrypted conflict copies");
                return;
            }
        };
        self.e2ee.editor.copy_index_checked = true;
        for original_id in ids {
            if self
                .e2ee
                .editor
                .pending_conflict_copies
                .contains_key(&original_id)
            {
                continue;
            }
            match crate::e2ee::load_conflict_copy_pending(
                self.e2ee_store.as_ref(),
                &key,
                &workspace_id,
                &member_id,
                &original_id,
            ) {
                Ok(Some(pending)) => {
                    if self
                        .e2ee
                        .editor
                        .pending_copy_committed(&pending.copy_page_id)
                    {
                        if let Err(error) = crate::e2ee::delete_conflict_copy_pending(
                            self.e2ee_store.as_ref(),
                            &workspace_id,
                            &member_id,
                            &original_id,
                        ) {
                            tracing::warn!(%error, original_id, "failed to clear committed conflict copy");
                        } else {
                            let _ = crate::e2ee::delete_conflict_draft(
                                self.e2ee_store.as_ref(),
                                &workspace_id,
                                &member_id,
                                &original_id,
                            );
                        }
                    } else {
                        self.e2ee.editor.restore_pending_conflict_copy(pending);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%error, original_id, "failed to restore encrypted conflict copy");
                }
            }
        }
    }

    fn persist_encrypted_conflict_drafts(&mut self) {
        let Some(key) = self.encrypted_draft_storage_key() else {
            return;
        };
        let workspace_id = self.workspace.settings.id.clone();
        let member_id = self.current_member_id();
        let wanted: HashMap<String, (u64, Page)> = self
            .e2ee
            .editor
            .conflict_drafts_to_persist()
            .into_iter()
            .map(|(id, revision, page)| (id, (revision, page)))
            .collect();
        let persisted_ids = self.e2ee.editor.persisted_conflict_draft_ids();
        for page_id in persisted_ids {
            if wanted.contains_key(&page_id) {
                continue;
            }
            if let Err(error) = crate::e2ee::delete_conflict_draft(
                self.e2ee_store.as_ref(),
                &workspace_id,
                &member_id,
                &page_id,
            ) {
                tracing::warn!(%error, page_id, "failed to delete resolved encrypted conflict draft");
            } else {
                self.e2ee.editor.forget_conflict_draft_persisted(&page_id);
            }
        }
        for (page_id, (revision, page)) in wanted {
            if self.e2ee.editor.persisted_conflict_draft(&page_id) == Some(&page) {
                continue;
            }
            match crate::e2ee::store_conflict_draft(
                self.e2ee_store.as_ref(),
                &key,
                &workspace_id,
                &member_id,
                &page,
                revision,
            ) {
                Ok(()) => self
                    .e2ee
                    .editor
                    .mark_conflict_draft_persisted(&page_id, page),
                Err(error) => {
                    tracing::warn!(%error, page_id, "failed to persist encrypted conflict draft");
                }
            }
        }
    }

    fn restore_encrypted_conflict_drafts(&mut self) {
        let Some(key) = self.encrypted_draft_storage_key() else {
            return;
        };
        let workspace_id = self.workspace.settings.id.clone();
        let member_id = self.current_member_id();
        let eligible = self
            .e2ee
            .editor
            .encrypted_page_ids_eligible_for_draft_restore();
        for page_id in eligible {
            if self
                .e2ee
                .editor
                .persisted_conflict_draft(&page_id)
                .is_some()
            {
                continue;
            }
            match crate::e2ee::load_conflict_draft(
                self.e2ee_store.as_ref(),
                &key,
                &workspace_id,
                &member_id,
                &page_id,
            ) {
                Ok(Some((draft, _revision))) => {
                    if self
                        .e2ee
                        .editor
                        .restore_persisted_conflict_draft(&page_id, draft.clone())
                    {
                        self.e2ee
                            .editor
                            .mark_conflict_draft_persisted(&page_id, draft);
                    }
                    self.e2ee
                        .editor
                        .draft_lookup
                        .insert(page_id.clone(), DraftLookupState::Restored);
                }
                Ok(None) => {
                    self.e2ee
                        .editor
                        .draft_lookup
                        .insert(page_id, DraftLookupState::Absent);
                }
                Err(error) => {
                    tracing::warn!(%error, page_id, "failed to restore encrypted conflict draft");
                    self.e2ee
                        .editor
                        .draft_lookup
                        .insert(page_id, DraftLookupState::Failed);
                }
            }
        }
    }

    fn update_encrypted_permission(&mut self, change: PermissionChange) {
        if !self.encrypted_pages_verified()
            || self.e2ee.editor.job.is_some()
            || self.e2ee.editor.dirty()
            || self.e2ee.editor.error.is_some()
        {
            return;
        }
        let Some(entry) = self
            .e2ee
            .editor
            .pages
            .as_ref()
            .and_then(|pages| pages.get(self.e2ee.editor.selected))
        else {
            return;
        };
        if entry.page != entry.remote {
            return;
        }
        let page = entry.remote.clone();
        let revision = entry.revision;
        let input = SessionInputs::new(self);
        let generation = self.e2ee.editor.edit_generation;
        self.run_editor_job(true, generation, move |client| {
            let saved = input
                .sharing(client)
                .set_permission(&page, revision, change)
                .map_err(Failure::sharing)?;
            Ok(Outcome::Saved(Entry::managed(page, saved, &input.member)))
        });
    }

    pub(in crate::ui) fn save_encrypted_editor(&mut self, ctx: &egui::Context, intent: SaveIntent) {
        if !self.encrypted_pages_verified() {
            return;
        }
        let editor = &mut self.e2ee.editor;
        let Some(since) = editor.dirty_since else {
            return;
        };
        let autosave = matches!(intent, SaveIntent::Autosave);
        if !editor.can_save() || (autosave && editor.error.is_some()) {
            return;
        }
        let elapsed = ctx.input(|input| input.time) - since;
        if autosave && elapsed < SAVE_DELAY {
            ctx.request_repaint_after(Duration::from_secs_f64(SAVE_DELAY - elapsed));
            return;
        }
        let Some(entry) = editor.entry() else { return };
        let page = entry.page.clone();
        let revision = entry.revision;
        let epoch = entry.group.as_ref().map(|group| group.epoch);
        let input = SessionInputs::new(self);
        let key = self.e2ee.content_key.clone();
        let generation = self.e2ee.editor.edit_generation;
        self.run_editor_job(true, generation, move |client| {
            if let Some(epoch) = epoch {
                let saved = input
                    .sharing(client)
                    .save(&page, revision, epoch)
                    .map_err(Failure::sharing)?;
                return Ok(Outcome::Saved(Entry::managed(page, saved, &input.member)));
            }
            let key = key.ok_or_else(|| {
                Failure::Message(ui_text("Unlock this workspace to open encrypted pages."))
            })?;
            let key = derive_page_key(&key, &input.workspace, &page.id).map_err(|_| {
                Failure::Message(ui_text("Could not prepare the encrypted page key."))
            })?;
            let blob = encrypt_page_content(&page, &key, &input.workspace)
                .map_err(|_| Failure::Message(ui_text("Could not encrypt the page.")))?;
            let saved = client
                .put_e2ee_page_v2(
                    &page.id,
                    &EncryptedE2eePageInput {
                        blob,
                        expected_revision: Some(revision),
                    },
                )
                .map_err(Failure::save)?;
            Ok(Outcome::Saved(Entry::private(page, saved.revision)))
        });
        if self.e2ee.editor.job.is_some() {
            ctx.request_repaint_after(JOB_POLL);
        }
    }

    fn complete_editor_job(&mut self, result: Result<Outcome, Failure>, generation: u64) {
        let editor = &mut self.e2ee.editor;
        editor.job = None;
        let mut request_conflict_refresh = false;
        match result {
            Ok(Outcome::Loaded {
                cursor,
                pages,
                issues,
                members,
                devices,
            }) => {
                editor.catalog_cursor = Some(cursor);
                let selected = editor
                    .pages
                    .as_ref()
                    .and_then(|pages| pages.get(editor.selected))
                    .map(|entry| entry.page.id.clone());
                let previous = editor.pages.take().unwrap_or_default();
                let _edited = editor.edit_generation != generation;
                let mut merged = Vec::with_capacity(pages.len() + previous.len());
                let mut loaded_ids = std::collections::BTreeSet::new();
                for loaded in pages {
                    loaded_ids.insert(loaded.page.id.clone());
                    let kept = previous
                        .iter()
                        .find(|entry| entry.page.id == loaded.page.id)
                        .filter(|entry| entry.has_draft())
                        .cloned();
                    if let Some(mut entry) = kept {
                        entry.merge_confirmed(loaded);
                        if entry.state == EntryState::Conflict {
                            editor.editing_cycle.record_conflicts(1);
                        }
                        merged.push(entry);
                    } else {
                        merged.push(loaded);
                    }
                }
                for mut old in previous {
                    if loaded_ids.contains(&old.page.id) || !old.has_draft() {
                        continue;
                    }
                    // A new unsaved page or a draft whose remote row vanished
                    // stays in the editor; a vanished confirmed page is a conflict.
                    if old.revision > 0 {
                        old.state = EntryState::Conflict;
                    }
                    merged.push(old);
                }
                editor.selected = selected
                    .as_ref()
                    .and_then(|selected| merged.iter().position(|entry| &entry.page.id == selected))
                    .unwrap_or_default();
                if merged.get(editor.selected).map(|entry| &entry.page.id) != selected.as_ref() {
                    editor.access_open = false;
                }
                editor.pages = Some(merged);
                editor.issues = issues;
                editor.members = members;
                editor.devices = devices;
            }
            Ok(Outcome::CatalogUnchanged { cursor }) => {
                editor.catalog_cursor = Some(cursor);
            }
            Ok(Outcome::CatalogDelta {
                cursor,
                entries,
                removed_pages,
                issues,
                members,
                devices,
            }) => {
                editor.catalog_cursor = Some(cursor);
                let loaded_ids: std::collections::BTreeSet<String> =
                    entries.iter().map(|entry| entry.page.id.clone()).collect();
                let mut issue_map: std::collections::BTreeMap<String, SharedPageIssue> = editor
                    .issues
                    .iter()
                    .filter(|issue| {
                        !removed_pages.contains(&issue.page_id)
                            && !loaded_ids.contains(&issue.page_id)
                    })
                    .cloned()
                    .map(|issue| (issue.page_id.clone(), issue))
                    .collect();
                if let Some(issues) = issues {
                    for issue in issues {
                        issue_map.insert(issue.page_id.clone(), issue);
                    }
                }
                editor.issues = issue_map.values().cloned().collect();
                if let Some(members) = members {
                    editor.members = members;
                }
                if let Some(devices) = devices {
                    editor.devices = devices;
                }
                let selected = editor
                    .pages
                    .as_ref()
                    .and_then(|pages| pages.get(editor.selected))
                    .map(|entry| entry.page.id.clone());
                let previous = editor.pages.take().unwrap_or_default();
                let mut merged: Vec<Entry> = previous
                    .into_iter()
                    .filter_map(|mut old| {
                        if removed_pages.contains(&old.page.id) {
                            if old.has_draft() {
                                old.state = EntryState::Conflict;
                                Some(old)
                            } else {
                                None
                            }
                        } else {
                            Some(old)
                        }
                    })
                    .collect();
                for loaded in entries {
                    if let Some(existing) = merged
                        .iter_mut()
                        .find(|entry| entry.page.id == loaded.page.id)
                    {
                        if existing.has_draft() {
                            existing.merge_confirmed(loaded);
                        } else {
                            *existing = loaded;
                        }
                    } else {
                        merged.push(loaded);
                    }
                }
                for entry in &mut merged {
                    if loaded_ids.contains(&entry.page.id) {
                        continue;
                    }
                    if entry.state != EntryState::Conflict
                        && let Some(issue) = issue_map.get(&entry.page.id)
                    {
                        entry.state = EntryState::from_issue(issue.state);
                    }
                }
                merged.sort_by(|left, right| {
                    (&left.page.title, &left.page.id).cmp(&(&right.page.title, &right.page.id))
                });
                editor.selected = selected
                    .as_ref()
                    .and_then(|selected| merged.iter().position(|entry| &entry.page.id == selected))
                    .unwrap_or_default();
                if merged.get(editor.selected).map(|entry| &entry.page.id) != selected.as_ref() {
                    editor.access_open = false;
                }
                editor.pages = Some(merged);
            }
            Ok(Outcome::Saved(saved)) => {
                if let Some(editor) = self.e2ee.editor.pages.as_mut()
                    && let Some(entry) = editor.get_mut(self.e2ee.editor.selected)
                {
                    let draft_unchanged = entry.page == saved.page;
                    entry.remote = saved.page;
                    entry.revision = saved.revision;
                    entry.group = saved.group;
                    entry.access = saved.access;
                    entry.state = saved.state;
                    if draft_unchanged {
                        self.e2ee.editor.dirty_since = None;
                        self.e2ee.editor.editing_cycle.confirm_saved(false);
                    } else {
                        self.e2ee.editor.editing_cycle.observe_draft(true);
                    }
                }
            }
            Ok(Outcome::Recovered(saved)) => {
                if let Some(pages) = self.e2ee.editor.pages.as_mut()
                    && let Some(entry) = pages.get_mut(self.e2ee.editor.selected)
                {
                    entry.remote = saved.page.clone();
                    entry.page = saved.page;
                    entry.revision = saved.revision;
                    entry.group = saved.group;
                    entry.access = saved.access;
                    entry.state = saved.state;
                    let page_id = entry.page.id.clone();
                    self.e2ee
                        .editor
                        .issues
                        .retain(|issue| issue.page_id != page_id);
                    self.e2ee.editor.editing_cycle.recovery_completed(false);
                    self.e2ee.editor.next_refresh = 0.;
                }
            }
            Ok(Outcome::SharingEnrollment { member_id, device }) => {
                self.e2ee.shared_member = Some(member_id);
                match device {
                    Ok((device_id, signing_key)) => {
                        self.e2ee.device_id = Some(device_id);
                        self.e2ee.device_public_key = Some(signing_key);
                        self.e2ee.device_trusted = true;
                        self.e2ee.shared_access = true;
                        editor.next_refresh = 0.;
                        editor.catalog_cursor = None;
                        editor.pages = None;
                        editor.issues.clear();
                    }
                    Err(error) => editor.error = Some(error),
                }
            }
            Err(error) => {
                if matches!(error, Failure::Conflict)
                    && editor.dirty()
                    && let Some(entry) = editor.entry()
                {
                    entry.state = EntryState::Conflict;
                    editor.editing_cycle.record_conflicts(1);
                    request_conflict_refresh = true;
                } else {
                    editor.error = Some(error);
                }
            }
        }
        self.e2ee.editor.invalidate_conflict_comparison();
        self.confirm_encrypted_conflict_copies();
        self.restore_encrypted_conflict_copies();
        self.restore_encrypted_conflict_drafts();
        self.persist_encrypted_conflict_copies();
        self.persist_encrypted_conflict_drafts();
        if request_conflict_refresh {
            self.refresh_encrypted_pages_after_conflict();
        }
    }

    fn run_editor_job(
        &mut self,
        writes: bool,
        generation: u64,
        job: impl FnOnce(&mut Client<DesktopApi>) -> Result<Outcome, Failure> + Send + 'static,
    ) {
        self.e2ee.editor.error = None;
        if self.remote.is_remote() {
            match self.session.client().api().spawn_remote_job(job) {
                Ok(Some(receiver)) => {
                    self.e2ee.editor.job = Some(Job {
                        receiver,
                        writes,
                        generation,
                    })
                }
                Ok(None) => self.complete_editor_job(
                    Err(Failure::Message(ui_text("Remote session unavailable."))),
                    generation,
                ),
                Err(error) => {
                    self.complete_editor_job(Err(Failure::Message(error.to_string())), generation)
                }
            }
        } else {
            let result = job(self.session.client_mut());
            self.complete_editor_job(result, generation);
        }
    }
}
