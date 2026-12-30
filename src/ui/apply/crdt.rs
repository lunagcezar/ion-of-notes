//! Command family: crdt.

use crate::server::realtime::Awareness;

use super::super::app::IonOfNotesApp;
use super::super::commands::Command;
impl IonOfNotesApp {
    /// Retry CRDT updates that could not enter the remote worker queue.
    pub(super) fn flush_pending_crdt(&mut self) {
        while let Some((page_id, block_id, text, update, generation)) =
            self.pending_crdt.first().cloned()
        {
            if !self.dispatch_crdt_update(page_id, block_id, text, update, generation, true) {
                break;
            }
            self.pending_crdt.remove(0);
        }
    }

    /// Sync blocks created or removed by a structural command.
    pub(super) fn sync_crdt_structure(&mut self) {
        let page_id = self.current_page.clone();
        if page_id == self.collaboration.page
            && let Some(page) = self.workspace.page(&page_id).cloned()
        {
            self.collaboration.crdt.sync_new_blocks(&page);
        }
        self.workspace.blocks_changed();
        self.comments.borrow_mut().invalidate();
    }

    pub(super) fn apply_crdt(&mut self, command: Command) {
        match command {
            Command::CrdtTextChanged {
                page_id,
                block_id,
                text,
            } => {
                if !self
                    .workspace
                    .page(&page_id)
                    .is_some_and(|page| page.editable())
                {
                    return;
                }
                // Comment excerpts quote block text, so a pending projection
                // must be rebuilt after an edit (spec-182).
                self.comments.borrow_mut().invalidate();
                if page_id == self.collaboration.page {
                    // Track the edit in both modes so comment anchors follow
                    // the text; only a remote target needs the Yrs update
                    // (spec-141, spec-183).
                    let edit = self.collaboration.crdt.track_text(&block_id, &text);
                    if let Some(edit) = edit {
                        let moved = crate::model::rebase_comments_for_block(
                            &mut self.workspace.comments,
                            &block_id,
                            &edit,
                        );
                        if moved > 0 {
                            self.last_committed.comments = self.workspace.comments.clone();
                            self.comments.borrow_mut().invalidate();
                        }
                        if self.remote.is_remote()
                            && let Ok(update) =
                                self.collaboration.crdt.apply_text_edit(&block_id, &edit)
                        {
                            self.flush_pending_crdt();
                            let generation = self.collaboration.crdt.generation();
                            if !self.dispatch_crdt_update(
                                page_id.clone(),
                                block_id.clone(),
                                text.clone(),
                                update.clone(),
                                generation,
                                false,
                            ) {
                                // Never block the UI on an HTTP round trip when
                                // the worker queue is full (spec-141).
                                if self.pending_crdt.len() >= 512 {
                                    self.pending_crdt.remove(0);
                                }
                                self.pending_crdt
                                    .push((page_id, block_id, text, update, generation));
                            }
                        }
                    }
                }
            }
            Command::CrdtCursor {
                page_id,
                block_id,
                index,
                selection_end,
            } => {
                let state = (block_id.clone(), index, selection_end);
                if self.collaboration.last_awareness.as_ref() != Some(&state) {
                    self.collaboration.last_awareness = Some(state);
                    let awareness = Awareness {
                        session_id: self.collaboration.session.clone(),
                        member_id: "m-owner".to_string(),
                        name: "You".to_string(),
                        color: self.collaboration.color.clone(),
                        page_id,
                        block_id,
                        index,
                        selection_end,
                    };
                    let _ = self.session.client_mut().publish_awareness(&awareness);
                }
            }
            other => debug_assert!(false, "unexpected crdt command: {other:?}"),
        }
    }
}
