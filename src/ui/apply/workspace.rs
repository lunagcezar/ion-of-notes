//! Command family: workspace.

use crate::model::Workspace;

use super::super::app::IonOfNotesApp;
use super::super::commands::Command;
impl IonOfNotesApp {
    pub(super) fn apply_workspace(&mut self, command: Command, ctx: &egui::Context) -> bool {
        let mut had_undo_redo = false;
        match command {
            Command::ResetWorkspace => {
                match self
                    .session
                    .client_mut()
                    .replace_workspace_v2(&Workspace::seed("ion-of-notes"))
                {
                    Ok(_) => self.pending_reload = true,
                    Err(error) => self.page_status = Some(error.to_string()),
                }
            }
            // ---- Editing history / misc --------------------------------
            Command::Undo => {
                let page_id = self.current_page.clone();
                let before = self.workspace.page(&page_id).cloned();
                if let Some(entry) = self.undo_stack.pop() {
                    entry.undo(&mut self.workspace);
                    if let Some(before) = &before
                        && let Some(after) = self.workspace.page(&page_id).cloned()
                    {
                        crate::model::rebase_comments_between_pages(
                            &mut self.workspace.comments,
                            before,
                            &after,
                        );
                        self.last_committed.comments = self.workspace.comments.clone();
                    }
                    self.comments.borrow_mut().invalidate();
                    self.redo_stack.push(entry);
                }
                had_undo_redo = true;
            }
            Command::Redo => {
                let page_id = self.current_page.clone();
                let before = self.workspace.page(&page_id).cloned();
                if let Some(entry) = self.redo_stack.pop() {
                    entry.redo(&mut self.workspace);
                    if let Some(before) = &before
                        && let Some(after) = self.workspace.page(&page_id).cloned()
                    {
                        crate::model::rebase_comments_between_pages(
                            &mut self.workspace.comments,
                            before,
                            &after,
                        );
                        self.last_committed.comments = self.workspace.comments.clone();
                    }
                    self.comments.borrow_mut().invalidate();
                    self.undo_stack.push(entry);
                }
                had_undo_redo = true;
            }
            Command::DuplicatePage | Command::DuplicateSidebarPage(_) => {
                let source = match &command {
                    Command::DuplicateSidebarPage(id) => id.clone(),
                    _ => self.current_page.clone(),
                };
                let eligible = self
                    .workspace
                    .page(&source)
                    .is_some_and(|page| !page.locked && !page.trashed);
                if !eligible {
                    return had_undo_redo;
                }
                self.request_duplicate_page(source, ctx.input(|input| input.time));
            }
            Command::Reload => self.pending_reload = true,
            Command::CopyLink => {
                ctx.copy_text(format!("ion-of-notes://page/{}", self.current_page));
            }
            Command::CopyPageLink(id) => {
                ctx.copy_text(format!("ion-of-notes://page/{id}"));
            }
            Command::CopyPageName => {
                let name = self
                    .workspace
                    .page(&self.current_page)
                    .map(|p| p.title.clone())
                    .unwrap_or_else(|| "Untitled".to_string());
                ctx.copy_text(name);
            }
            Command::CloseAll => {
                self.close_overlays();
                self.library_open = false;
            }
            other => debug_assert!(false, "unexpected workspace command: {other:?}"),
        }
        had_undo_redo
    }

    /// Duplicate only after the source page's pending edit base is confirmed;
    /// otherwise remember the request and retry once the save settles (spec 0780).
    pub(super) fn request_duplicate_page(&mut self, source: String, now: f64) {
        if self.duplicate_source_is_confirmed() {
            self.pending_duplicate_page = None;
            self.execute_duplicate_page(source);
            return;
        }
        self.pending_duplicate_page = Some(source);
        self.pending_edits.mark(now);
    }

    pub(super) fn retry_pending_duplicate_page(&mut self, now: f64) {
        let Some(source) = self.pending_duplicate_page.clone() else {
            return;
        };
        let eligible = self
            .workspace
            .page(&source)
            .is_some_and(|page| !page.locked && !page.trashed);
        if !eligible {
            self.pending_duplicate_page = None;
            return;
        }
        if self.duplicate_source_is_confirmed() {
            self.pending_duplicate_page = None;
            self.execute_duplicate_page(source);
        } else if !self.pending_edits.is_pending() {
            self.pending_edits.mark(now);
        }
    }

    fn duplicate_source_is_confirmed(&self) -> bool {
        self.last_committed.diff(&self.workspace).is_empty()
            && !(self.remote.is_remote() && self.remote_commit_busy())
    }

    /// Reconcile one authoritative workspace confirmation through the shared
    /// controller and record any conflict for diagnostics (spec 0785). A
    /// conflict suspends autosave until an explicit resolution (spec 0799).
    pub fn apply_workspace_confirmation(&mut self, confirmed: Workspace) {
        let outcome = self
            .confirmation
            .confirm(&self.last_committed, &self.workspace, &confirmed);
        self.last_committed = confirmed;
        self.workspace = outcome.workspace;
        if !crate::model::ConflictPolicy::autosave_allowed(&outcome.conflicts) {
            self.pending_edits.force();
            self.page_status = Some(
                "Some local changes conflict with the server. Review and resolve them before saving."
                    .into(),
            );
        }
        self.comments.borrow_mut().invalidate();
        *self.sidebar_rows.borrow_mut() = Default::default();
    }

    /// Latest conflicts reported by the confirmation controller.
    pub fn workspace_conflicts(&self) -> &[crate::model::WorkspaceConflict] {
        self.confirmation.conflicts()
    }

    /// Current editor save lifecycle, including the explicit conflict gate.
    pub fn editor_save_state(&self) -> crate::ui::EditorSaveState {
        use crate::ui::EditorSaveState;
        if self.confirmation.has_conflicts() {
            return EditorSaveState::Conflicted;
        }
        if self.recovery_baseline.is_some() || self.recovery_message.is_some() {
            return EditorSaveState::RecoveryRequired;
        }
        if self.remote.workspace_confirmation_pending || self.remote.workspace_fetch_in_flight {
            return EditorSaveState::ConfirmationPending;
        }
        if self.remote.saves_in_flight > 0
            || self.remote.replace_in_flight
            || self.remote.crdt_commit_in_flight
            || self.remote.crdt_sync_in_flight.is_some()
            || self.remote.crdt_updates_in_flight > 0
        {
            return EditorSaveState::Saving;
        }
        if !self.last_committed.diff(&self.workspace).is_empty()
            || self.pending_edits.is_pending()
            || !self.pending_crdt.is_empty()
        {
            return EditorSaveState::Dirty;
        }
        EditorSaveState::Clean
    }

    /// Explicit conflict resolution: keep the local draft and allow the next
    /// autosave to submit it against the confirmed page edit token.
    pub fn resolve_workspace_conflicts_keep_local(&mut self) -> bool {
        self.resolve_workspace_conflicts(crate::model::ConflictResolution::KeepLocal)
    }

    /// Explicit conflict resolution: keep the confirmed remote resources for
    /// every conflicted field/page/collection and discard only those local
    /// conflict values, preserving independent non-conflicted local changes.
    pub fn resolve_workspace_conflicts_keep_remote(&mut self) -> bool {
        self.resolve_workspace_conflicts(crate::model::ConflictResolution::KeepRemote)
    }

    /// Shared explicit conflict-resolution entry point for conventional
    /// editors (spec 0810).
    pub fn resolve_workspace_conflicts(
        &mut self,
        resolution: crate::model::ConflictResolution,
    ) -> bool {
        use crate::model::ConflictResolution;
        if !crate::model::ConflictPolicy::requires_explicit_choice(self.confirmation.conflicts()) {
            return false;
        }
        if resolution == ConflictResolution::KeepLocal {
            self.confirmation.clear_conflicts();
            self.pending_edits.force();
            self.page_status = None;
            return true;
        }
        let mut local_copies = Vec::new();
        if resolution == ConflictResolution::SaveAsCopy {
            let conflicts = self.confirmation.conflicts().to_vec();
            let mut copied = std::collections::BTreeSet::new();
            for conflict in conflicts {
                if let Some(id) = conflict.resource.strip_prefix("page.")
                    && copied.insert(id.to_string())
                    && let Some(local_page) = self.workspace.page(id).cloned()
                {
                    let mut copy = local_page;
                    copy.id = uuid::Uuid::new_v4().to_string();
                    copy.title = format!("{} (conflict copy)", copy.title);
                    copy.parent = None;
                    fn reidentify(blocks: &mut [crate::model::Block]) {
                        for block in blocks {
                            block.id = uuid::Uuid::new_v4().to_string();
                            reidentify(&mut block.children);
                        }
                    }
                    reidentify(&mut copy.blocks);
                    local_copies.push(copy);
                }
            }
        }
        let conflicts = self.confirmation.conflicts().to_vec();
        let confirmed = self.last_committed.clone();
        for conflict in conflicts {
            if conflict.resource == "workspace" {
                match conflict.field.as_str() {
                    "name" => self.workspace.name = confirmed.name.clone(),
                    "settings" => self.workspace.settings = confirmed.settings.clone(),
                    _ => {}
                }
                continue;
            }
            if conflict.resource == "workspace.pages" && conflict.field == "order" {
                let mut pages = confirmed.pages.clone();
                for page in &self.workspace.pages {
                    if !pages.iter().any(|existing| existing.id == page.id) {
                        pages.push(page.clone());
                    }
                }
                self.workspace.replace_pages(pages);
                continue;
            }
            if let Some(id) = conflict.resource.strip_prefix("page.") {
                if let Some(remote) = confirmed.page(id).cloned()
                    && let Some(slot) = self.workspace.page_mut(id)
                {
                    *slot = remote;
                }
                continue;
            }
            match conflict.resource.as_str() {
                "workspace.comments" => {
                    self.workspace.comments = confirmed.comments.clone();
                }
                "workspace.databases" => {
                    self.workspace.databases = confirmed.databases.clone();
                }
                "workspace.data_sources" => {
                    self.workspace.data_sources = confirmed.data_sources.clone();
                }
                "workspace.views" => {
                    self.workspace.views = confirmed.views.clone();
                }
                "workspace.file_uploads" => {
                    self.workspace.file_uploads = confirmed.file_uploads.clone();
                }
                "workspace.assets" => {
                    self.workspace.assets = confirmed.assets.clone();
                }
                _ => {}
            }
        }
        for copy in local_copies {
            let _ = self.workspace.add_page(copy);
        }
        self.confirmation.clear_conflicts();
        self.pending_edits.force();
        self.page_status = None;
        self.comments.borrow_mut().invalidate();
        *self.sidebar_rows.borrow_mut() = Default::default();
        true
    }

    /// Read-only access to the active workspace draft for diagnostics/tests.
    pub fn active_workspace(&self) -> &Workspace {
        &self.workspace
    }

    fn execute_duplicate_page(&mut self, source: String) {
        if self.remote.worker.is_some() {
            if !self.dispatch_duplicate_page(source.clone()) {
                self.pending_duplicate_page = Some(source);
            }
            return;
        }
        match self.session.client_mut().duplicate_page_v2(&source) {
            Ok(copy) => {
                let id = copy.id.clone();
                match self.session.client_mut().workspace_v2() {
                    Ok(confirmed) => {
                        self.apply_workspace_confirmation(confirmed);
                    }
                    Err(_) => {
                        let _ = self.workspace.add_page(copy.clone());
                        let _ = self.last_committed.add_page(copy);
                        self.apply_confirmed_local_revision();
                    }
                }
                self.open_in_tab(id);
            }
            Err(error) => self.page_status = Some(error.to_string()),
        }
    }
}
