//! Background remote request results and dispatch (spec-108).
//!
//! The UI enqueues blocking REST/CRDT work on [`RemoteWorker`] and polls the
//! results here. Local mode keeps the synchronous path.

use crate::collab::{MemberDraft, Share};
use crate::model::{Page, PageDiff, PageDraft};
use crate::ui::remote_worker::{RemoteCommand, RemoteResult};

use super::super::app::IonOfNotesApp;
use super::super::edit_queue::CommitPlan;
use super::set_block_text;

impl IonOfNotesApp {
    /// Drain finished remote jobs and apply them on the UI thread.
    pub(crate) fn poll_remote(&mut self, now: f64) {
        let Some(worker) = &self.remote.worker else {
            return;
        };
        let mut results = Vec::new();
        while let Some(result) = worker.try_recv() {
            results.push(result);
        }
        for result in results {
            self.apply_remote_result(result, now);
        }
        if self.remote.workspace_confirmation_pending
            && !self.remote.workspace_fetch_in_flight
            && let Some(worker) = self.remote.worker.as_ref()
            && worker.send(RemoteCommand::FetchWorkspace)
        {
            self.remote.workspace_fetch_in_flight = true;
        }
    }

    /// True while a commit is waiting for the worker.
    pub(crate) fn remote_commit_busy(&self) -> bool {
        self.remote.saves_in_flight > 0
            || self.remote.replace_in_flight
            || self.remote.crdt_commit_in_flight
            || self.remote.workspace_confirmation_pending
            || self.remote.workspace_fetch_in_flight
    }

    /// True when the only pending difference is block text/rich-text on the
    /// current page, which must travel through CRDT merge rather than a whole
    /// page PATCH that could overwrite concurrent remote edits (spec 0679).
    pub(crate) fn text_only_diff(&self, diff: &crate::model::PageDiff) -> bool {
        if !diff.added.is_empty()
            || !diff.removed.is_empty()
            || diff.reordered
            || diff.settings_changed
            || diff.comments_changed
            || diff.moved_image
            || diff.databases_changed
            || diff.changed.len() != 1
        {
            return false;
        }
        let page_id = &diff.changed[0];
        if page_id != &self.collaboration.page
            || self.last_committed.data_sources != self.workspace.data_sources
        {
            return false;
        }
        let (Some(old), Some(new)) = (
            self.last_committed.page(page_id),
            self.workspace.page(page_id),
        ) else {
            return false;
        };
        fn strip(blocks: &mut [crate::model::Block]) {
            for block in blocks {
                block.text.clear();
                block.rich_text.clear();
                block.last_edited_time.clear();
                block.last_edited_by = None;
                strip(&mut block.children);
            }
        }
        let mut old = old.clone();
        let mut new = new.clone();
        old.updated_at.clone_from(&new.updated_at);
        strip(&mut old.blocks);
        strip(&mut new.blocks);
        old == new
    }

    /// Enqueue one page save.
    pub(crate) fn dispatch_save(&mut self, page: Page) -> bool {
        let sent = {
            let Some(worker) = self.remote.worker.as_ref() else {
                return false;
            };
            worker.send(RemoteCommand::SavePage {
                page: Box::new(page),
            })
        };
        if sent {
            self.remote.saves_in_flight += 1;
        }
        sent
    }

    /// Enqueue a full-workspace replace.
    pub(crate) fn dispatch_replace(&mut self, workspace: crate::model::Workspace) -> bool {
        let sent = {
            let Some(worker) = self.remote.worker.as_ref() else {
                return false;
            };
            worker.send(RemoteCommand::ReplaceWorkspace {
                workspace: Box::new(workspace),
            })
        };
        if sent {
            self.remote.replace_in_flight = true;
        }
        sent
    }

    /// Enqueue a page creation. Returns false when the worker is unavailable
    /// or its queue is full, so the caller can fall back to the sync path.
    pub(crate) fn dispatch_create_page(
        &mut self,
        draft: PageDraft,
        open: crate::ui::commands::PeekMode,
    ) -> bool {
        let Some(worker) = self.remote.worker.as_ref() else {
            return false;
        };
        worker.send(RemoteCommand::CreatePage {
            draft,
            open: Some(open),
        })
    }

    /// Enqueue an incremental page duplicate command (spec 0767).
    pub(crate) fn dispatch_duplicate_page(&mut self, source_id: String) -> bool {
        let Some(worker) = self.remote.worker.as_ref() else {
            return false;
        };
        worker.send(RemoteCommand::DuplicatePage { source_id })
    }

    /// Enqueue a page creation for a sidebar shortcut without navigating.
    pub(crate) fn dispatch_create_sidebar_page(&mut self, draft: PageDraft) -> bool {
        let Some(worker) = self.remote.worker.as_ref() else {
            return false;
        };
        worker.send(RemoteCommand::CreatePage { draft, open: None })
    }

    /// Enqueue one invite batch.
    pub(crate) fn dispatch_invite_members(&mut self, drafts: Vec<MemberDraft>) -> bool {
        let Some(worker) = self.remote.worker.as_ref() else {
            return false;
        };
        worker.send(RemoteCommand::InviteMembers { drafts })
    }

    /// Enqueue one permission-grant update.
    pub(crate) fn dispatch_set_share(&mut self, share: Share) -> bool {
        let Some(worker) = self.remote.worker.as_ref() else {
            return false;
        };
        worker.send(RemoteCommand::SetShare { share })
    }

    /// Try to send one page's structure/property/row diff through CRDT.
    ///
    /// Returns false when the diff includes page metadata or data-source
    /// schema, or when the worker queue is full, so the caller uses REST.
    pub(crate) fn try_dispatch_crdt_commit(&mut self, diff: &PageDiff) -> bool {
        if !self.remote.is_remote()
            || !diff.added.is_empty()
            || !diff.removed.is_empty()
            || diff.reordered
            || diff.settings_changed
            || diff.comments_changed
            || diff.databases_changed
            || diff.changed.len() != 1
        {
            return false;
        }
        let page_id = diff.changed[0].clone();
        if page_id != self.collaboration.page {
            return false;
        }
        let Some(old) = self.last_committed.page(&page_id).cloned() else {
            return false;
        };
        let Some(new) = self.workspace.page(&page_id).cloned() else {
            return false;
        };
        let update = match self.collaboration.crdt.plan_page_changes(
            &old,
            &new,
            &self.last_committed,
            &self.workspace,
        ) {
            Ok(Some(update)) => update,
            _ => return false,
        };
        if self.dispatch_crdt_update(
            page_id,
            String::new(),
            String::new(),
            update,
            self.collaboration.crdt.generation(),
            false,
        ) {
            self.remote.crdt_commit_in_flight = true;
            self.remote.crdt_commit_baseline = Some(self.last_committed.clone());
            self.last_committed = self.workspace.clone();
            self.pending_edits.flushed();
            true
        } else {
            false
        }
    }

    /// Enqueue a commit plan; the pending edit is retried if the queue is full.
    pub(crate) fn dispatch_plan(&mut self, plan: &CommitPlan) {
        match plan {
            CommitPlan::None => {}
            CommitPlan::Update(ids) => {
                let pages: Vec<Page> = ids
                    .iter()
                    .filter_map(|id| self.workspace.page(id).cloned())
                    .collect();
                for page in pages {
                    self.dispatch_save(page);
                }
            }
            CommitPlan::Replace => {
                self.dispatch_replace(self.workspace.clone());
            }
        }
    }

    /// Enqueue a CRDT page sync. Returns false when the worker is unavailable.
    pub(crate) fn dispatch_crdt_sync(&mut self, page_id: String) -> bool {
        let sent = {
            let Some(worker) = self.remote.worker.as_ref() else {
                return false;
            };
            worker.send(RemoteCommand::CrdtSync {
                page_id: page_id.clone(),
            })
        };
        if sent {
            self.remote.crdt_sync_in_flight = Some(page_id);
        }
        sent
    }

    /// Enqueue a CRDT text update. Returns false when it could not be queued.
    pub(crate) fn dispatch_crdt_update(
        &mut self,
        page_id: String,
        block_id: String,
        text: String,
        update: Vec<u8>,
        generation: u64,
        resync: bool,
    ) -> bool {
        let sent = {
            let Some(worker) = self.remote.worker.as_ref() else {
                return false;
            };
            worker.send(RemoteCommand::CrdtUpdate {
                page_id,
                block_id,
                text,
                update,
                generation,
                resync,
            })
        };
        if sent {
            self.remote.crdt_updates_in_flight += 1;
        }
        sent
    }

    fn apply_remote_result(&mut self, result: RemoteResult, now: f64) {
        match result {
            RemoteResult::Search {
                query,
                version,
                result,
            } => {
                self.finish_search(&query, version, result, now);
            }
            RemoteResult::SavePage {
                page_id,
                result,
                workspace,
            } => {
                self.remote.saves_in_flight = self.remote.saves_in_flight.saturating_sub(1);
                match *result {
                    Ok(saved) => {
                        if let Some(local) = self.workspace.page_mut(&page_id) {
                            let mut candidate = local.clone();
                            candidate.edit_revision = saved.edit_revision;
                            *local = if candidate == saved {
                                saved.clone()
                            } else {
                                candidate
                            };
                        }
                        if let Some(committed) = self.last_committed.page_mut(&page_id) {
                            *committed = saved;
                        }
                        match workspace {
                            Some(confirmed) => {
                                let confirmed = *confirmed;
                                let base = self.last_committed.clone();
                                let local = self.workspace.clone();
                                let merged = crate::model::reconcile_workspace_confirmation(
                                    &base, &local, &confirmed,
                                );
                                self.last_committed = confirmed;
                                self.workspace = merged;
                                self.comments.borrow_mut().invalidate();
                                *self.sidebar_rows.borrow_mut() = Default::default();
                            }
                            None => {
                                // The PATCH committed; only the confirmation
                                // snapshot read failed. Retry the read instead
                                // of resending the page PATCH (spec 0779).
                                self.remote.workspace_confirmation_pending = true;
                            }
                        }
                    }
                    Err(error) => self.report_save_error(&error),
                }
                if !self.remote_commit_busy() {
                    self.finish_remote_commit(now);
                }
            }
            RemoteResult::ReplaceWorkspace { result } => {
                self.remote.replace_in_flight = false;
                match *result {
                    Ok(saved) => {
                        self.workspace.version = saved.version;
                        self.workspace.revision_digest = saved.revision_digest.clone();
                        self.last_committed = saved;
                    }
                    Err(error) => self.report_save_error(&error),
                }
                self.finish_remote_commit(now);
            }
            RemoteResult::WorkspaceSnapshot { result } => {
                self.remote.workspace_fetch_in_flight = false;
                match result {
                    Ok(confirmed) => {
                        let confirmed = *confirmed;
                        let base = self.last_committed.clone();
                        let local = self.workspace.clone();
                        let merged = crate::model::reconcile_workspace_confirmation(
                            &base, &local, &confirmed,
                        );
                        self.last_committed = confirmed;
                        self.workspace = merged;
                        self.remote.workspace_confirmation_pending = false;
                        self.saves.request_error = None;
                        self.comments.borrow_mut().invalidate();
                        *self.sidebar_rows.borrow_mut() = Default::default();
                        self.finish_remote_commit(now);
                    }
                    Err(error) => {
                        self.report_save_error(&error);
                        self.pending_edits.mark(now);
                    }
                }
            }
            RemoteResult::CreatePage { result, open } => match (result, open) {
                (Ok(page), Some(open)) => self.finish_created_page(*page, open),
                (Ok(page), None) => self.finish_created_sidebar_shortcut(*page),
                (Err(error), Some(open)) => self.page_creation_failed(open, error),
                (Err(error), None) => self.page_status = Some(error),
            },
            RemoteResult::DuplicatePage { result, workspace } => match result {
                Ok(copy) => {
                    let copy = *copy;
                    let id = copy.id.clone();
                    if let Some(confirmed) = workspace {
                        let confirmed = *confirmed;
                        let merged = crate::model::reconcile_workspace_confirmation(
                            &self.last_committed,
                            &self.workspace,
                            &confirmed,
                        );
                        self.last_committed = confirmed;
                        self.workspace = merged;
                    } else {
                        let _ = self.workspace.add_page(copy.clone());
                        let _ = self.last_committed.add_page(copy);
                    }
                    self.comments.borrow_mut().invalidate();
                    *self.sidebar_rows.borrow_mut() = Default::default();
                    self.open_in_tab(id);
                }
                Err(error) => self.page_status = Some(error),
            },
            RemoteResult::Members(result) => self.finish_members(result),
            RemoteResult::PageShares { page_id, result } => {
                if self.current_page == page_id
                    && let Ok(shares) = result
                {
                    self.sharing.general_access = crate::collab::general_access(&shares, &page_id);
                }
            }
            RemoteResult::SidebarShares(result) => {
                if let Ok(shares) = result {
                    self.update_sidebar_shares(&shares);
                }
            }
            RemoteResult::People(outcome) => self.finish_people_operation(outcome),
            RemoteResult::InviteMembers { invited, errors } => {
                self.finish_invites(invited, errors);
            }
            RemoteResult::SetShare { share, result } => {
                self.finish_share(&share, result);
            }
            RemoteResult::CrdtSync { page_id, result } => {
                if self.remote.crdt_sync_in_flight.as_deref() == Some(page_id.as_str()) {
                    self.remote.crdt_sync_in_flight = None;
                }
                if page_id != self.collaboration.page {
                    return;
                }
                match result {
                    Ok(outcome) => {
                        if outcome.reset_required
                            || outcome.generation != self.collaboration.crdt.generation()
                        {
                            self.recover_crdt_reset(&page_id, &outcome.update, outcome.generation);
                        } else {
                            self.collaboration.crdt.set_generation(outcome.generation);
                            if self
                                .collaboration
                                .crdt
                                .apply_update(&outcome.update)
                                .is_ok()
                            {
                                if let Some(page) = self.workspace.page(&page_id).cloned() {
                                    self.collaboration.crdt.baseline_page(&page);
                                }
                                self.project_crdt_page();
                                if self.last_committed.diff(&self.workspace).is_empty() {
                                    self.saves.request_error = None;
                                    self.pending_edits.flushed();
                                }
                            }
                        }
                    }
                    Err(_) => {
                        if let Some(page) = self.workspace.page(&page_id).cloned() {
                            self.collaboration
                                .crdt
                                .open_page_with_workspace(&page, &self.workspace);
                        }
                    }
                }
            }
            RemoteResult::CrdtUpdate {
                page_id,
                block_id,
                text,
                update,
                generation,
                resync,
                result,
            } => {
                self.remote.crdt_updates_in_flight =
                    self.remote.crdt_updates_in_flight.saturating_sub(1);
                let structural = block_id.is_empty();
                match result {
                    Ok(outcome) => {
                        if outcome.workspace_revision > 0
                            && self.last_committed.revision_digest == outcome.base_revision_digest
                        {
                            self.workspace.version = outcome.workspace_revision;
                            self.workspace.revision_digest =
                                outcome.workspace_revision_digest.clone();
                            self.last_committed.version = outcome.workspace_revision;
                            self.last_committed.revision_digest = outcome.workspace_revision_digest;
                        }
                        if structural {
                            self.remote.crdt_commit_in_flight = false;
                            self.remote.crdt_commit_baseline = None;
                        }
                        if outcome.reset_required
                            || outcome.generation != self.collaboration.crdt.generation()
                        {
                            self.recover_crdt_reset(&page_id, &outcome.update, outcome.generation);
                        } else if !structural
                            && let Some(page) = self.last_committed.page_mut(&page_id)
                        {
                            set_block_text(&mut page.blocks, &block_id, &text);
                        }
                        let mut remaining = self.last_committed.diff(&self.workspace);
                        if !remaining.is_empty()
                            && !structural
                            && self.remote.crdt_updates_in_flight == 0
                            && self.pending_crdt.is_empty()
                            && self.text_only_diff(&remaining)
                            && let Some(page) = self.workspace.page(&page_id).cloned()
                            && let Some(slot) = self.last_committed.page_mut(&page_id)
                        {
                            *slot = page;
                            remaining = self.last_committed.diff(&self.workspace);
                        }
                        if remaining.is_empty() {
                            self.saves.request_error = None;
                            self.pending_edits.flushed();
                        }
                        if resync
                            && !outcome.reset_required
                            && outcome.generation == self.collaboration.crdt.generation()
                            && self.remote.crdt_sync_in_flight.is_none()
                        {
                            self.dispatch_crdt_sync(page_id.clone());
                        }
                    }
                    Err(error) => {
                        if structural {
                            self.remote.crdt_commit_in_flight = false;
                            if let Some(baseline) = self.remote.crdt_commit_baseline.take() {
                                self.last_committed = baseline;
                                self.pending_edits.mark(now);
                            }
                        } else if !self.last_committed.diff(&self.workspace).is_empty() {
                            let generation_changed = error.contains("generation changed");
                            if generation_changed {
                                self.dispatch_crdt_sync(page_id.clone());
                            } else {
                                let duplicate = self.pending_crdt.iter().any(
                                    |(
                                        pending_page,
                                        pending_block,
                                        pending_text,
                                        pending_update,
                                        pending_generation,
                                    )| {
                                        pending_page == &page_id
                                            && pending_block == &block_id
                                            && pending_text == &text
                                            && pending_update == &update
                                            && *pending_generation == generation
                                    },
                                );
                                if !duplicate {
                                    if self.pending_crdt.len() >= 512 {
                                        self.pending_crdt.remove(0);
                                    }
                                    self.pending_crdt.push((
                                        page_id.clone(),
                                        block_id.clone(),
                                        text.clone(),
                                        update.clone(),
                                        generation,
                                    ));
                                }
                            }
                            self.pending_edits.mark(now);
                        } else if error.contains("generation changed") {
                            self.dispatch_crdt_sync(page_id.clone());
                        }
                        self.report_save_error(&error);
                    }
                }
            }
            RemoteResult::CommentReceived(Ok(comment)) => self.insert_comment(comment),
            RemoteResult::CommentReceived(Err(error)) => {
                tracing::debug!(%error, "could not load a new comment")
            }
            comment @ (RemoteResult::CommentCreated { .. }
            | RemoteResult::CommentStateChanged { .. }
            | RemoteResult::CommentDeleted { .. }) => {
                self.apply_comment_result(comment);
            }
        }
    }

    fn finish_remote_commit(&mut self, now: f64) {
        if !self.pending_edits.is_pending() {
            return;
        }
        if self.last_committed.diff(&self.workspace).is_empty() {
            self.saves.request_error = None;
            self.pending_edits.flushed();
        } else {
            self.pending_edits.mark(now);
        }
    }
}
