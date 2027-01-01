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
                    .replace_workspace(&Workspace::seed("ion-of-notes"))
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
                if self.remote.worker.is_some() {
                    if !self.dispatch_duplicate_page(source) {
                        self.page_status = Some("The page duplication could not be queued.".into());
                    }
                    return had_undo_redo;
                }
                match self.session.client_mut().duplicate_page_v2(&source) {
                    Ok(copy) => {
                        let id = copy.id.clone();
                        match self.session.client_mut().workspace_v2() {
                            Ok(confirmed) => {
                                let merged = crate::model::reconcile_workspace_confirmation(
                                    &self.last_committed,
                                    &self.workspace,
                                    &confirmed,
                                );
                                self.last_committed = confirmed;
                                self.workspace = merged;
                                self.comments.borrow_mut().invalidate();
                                *self.sidebar_rows.borrow_mut() = Default::default();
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
}
