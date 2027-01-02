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
            Command::ToggleWorkspaceConflictCompare => {
                self.conflict_compare = !self.conflict_compare;
            }
            Command::RequestRemoteWorkspaceConflict => {
                if self.confirmation.has_conflicts() {
                    self.conflict_confirm_remote = true;
                }
            }
            Command::ConfirmRemoteWorkspaceConflict => {
                self.conflict_confirm_remote = false;
                let _ =
                    self.resolve_workspace_conflicts(crate::model::ConflictResolution::KeepRemote);
                if !self.confirmation.has_conflicts() {
                    self.conflict_compare = false;
                }
            }
            Command::CancelRemoteWorkspaceConflict => {
                self.conflict_confirm_remote = false;
            }
            Command::ResolveWorkspaceConflict(resolution) => {
                let _ = self.resolve_workspace_conflicts(resolution);
                if !self.confirmation.has_conflicts() {
                    self.conflict_compare = false;
                    self.conflict_confirm_remote = false;
                }
            }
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
        self.conflict_confirm_remote = false;
        if !crate::model::ConflictPolicy::autosave_allowed(&outcome.conflicts) {
            self.editing_cycle.record_conflicts(outcome.conflicts.len());
        } else {
            self.editing_cycle
                .observe_draft(!self.last_committed.diff(&self.workspace).is_empty());
        }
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
        if self.confirmation.has_conflicts()
            || matches!(
                self.editing_cycle.phase(),
                crate::model::EditingPhase::Conflicted
            )
        {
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
    /// editors (specs 0810/0826). Applies only conflicted fields/blocks/order
    /// or entities, verifies the resolution postcondition and integrity, and
    /// clears conflicts only after success.
    pub fn resolve_workspace_conflicts(
        &mut self,
        resolution: crate::model::ConflictResolution,
    ) -> bool {
        use crate::model::ConflictResolution;
        if !crate::model::ConflictPolicy::requires_explicit_choice(self.confirmation.conflicts()) {
            return false;
        }
        let Some(context) = self.confirmation.conflict_context().cloned() else {
            return false;
        };
        let conflicts = self.confirmation.conflicts().to_vec();
        if resolution == ConflictResolution::SaveAsCopy
            && !crate::model::ConflictPolicy::save_as_copy_supported(&conflicts, &context.local)
        {
            self.page_status = Some("This conflict type cannot be saved as a page copy.".into());
            return false;
        }
        let mut candidate = self.workspace.clone();
        if resolution == ConflictResolution::SaveAsCopy {
            let mut copied = std::collections::BTreeSet::new();
            for conflict in &conflicts {
                if let Some(id) = conflict.resource.strip_prefix("page.")
                    && copied.insert(id.to_string())
                    && let Some(local_page) = context.local.page(id).cloned()
                {
                    let mut copy = local_page;
                    copy.id = uuid::Uuid::new_v4().to_string();
                    copy.title = format!("{} (conflict copy)", copy.title);
                    copy.parent = None;
                    reidentify_conflict_copy_blocks(&mut copy.blocks, None);
                    for row in &mut copy.rows {
                        row.id = uuid::Uuid::new_v4().to_string();
                    }
                    copy.comments.clear();
                    if candidate.add_page(copy).is_err() {
                        self.page_status =
                            Some("Could not preserve the conflicted draft as a copy.".into());
                        return false;
                    }
                }
            }
        }
        if !crate::model::apply_workspace_conflict_resolution(
            &mut candidate,
            &context.local,
            &context.remote,
            &conflicts,
            resolution,
        ) || crate::model::WorkspaceIntegrity::validate(&candidate).is_err()
        {
            self.page_status =
                Some("The selected conflict resolution could not be applied safely.".into());
            return false;
        }
        self.workspace = candidate;
        self.confirmation.clear_conflicts();
        self.editing_cycle
            .resolve_conflicts(!self.last_committed.diff(&self.workspace).is_empty());
        self.conflict_compare = false;
        self.conflict_confirm_remote = false;
        self.pending_edits.force();
        self.page_status = None;
        self.comments.borrow_mut().invalidate();
        *self.sidebar_rows.borrow_mut() = Default::default();
        true
    }

    /// Keyboard access for the conventional conflict panel (spec 0828).
    pub(in crate::ui) fn collect_workspace_conflict_shortcuts(
        &self,
        ctx: &egui::Context,
        commands: &mut Vec<Command>,
    ) {
        if !self.confirmation.has_conflicts() {
            return;
        }
        let mut pending = Vec::new();
        ctx.input(|input| {
            for event in &input.events {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    continue;
                };
                if modifiers.ctrl && modifiers.shift {
                    match key {
                        egui::Key::L => pending.push(Command::ResolveWorkspaceConflict(
                            crate::model::ConflictResolution::KeepLocal,
                        )),
                        egui::Key::R => pending.push(Command::RequestRemoteWorkspaceConflict),
                        egui::Key::S => pending.push(Command::ResolveWorkspaceConflict(
                            crate::model::ConflictResolution::SaveAsCopy,
                        )),
                        egui::Key::Enter if self.conflict_confirm_remote => {
                            pending.push(Command::ConfirmRemoteWorkspaceConflict)
                        }
                        _ => {}
                    }
                } else if self.conflict_confirm_remote && *key == egui::Key::Escape {
                    pending.push(Command::CancelRemoteWorkspaceConflict);
                }
            }
        });
        commands.extend(pending);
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

fn reidentify_conflict_copy_blocks(blocks: &mut [crate::model::Block], parent: Option<&str>) {
    for block in blocks {
        let id = uuid::Uuid::new_v4().to_string();
        block.id = id.clone();
        block.parent_block = parent.map(str::to_string);
        reidentify_conflict_copy_blocks(&mut block.children, Some(&id));
    }
}
