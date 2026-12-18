//! Command family: workspace.

use crate::model::Workspace;
use uuid::Uuid;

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
                    Command::DuplicateSidebarPage(id) => id,
                    _ => &self.current_page,
                };
                if let Some(page) = self
                    .workspace
                    .page(source)
                    .filter(|page| !page.locked && !page.trashed)
                    .cloned()
                {
                    let mut copy = page;
                    copy.id = Uuid::new_v4().to_string();
                    copy.title = format!("{} (copy)", copy.title);
                    copy.favorite = false;
                    let new_id = copy.id.clone();
                    for (i, block) in copy.blocks.iter_mut().enumerate() {
                        block.id = format!("{new_id}-dup-{i}-{}", Uuid::new_v4());
                    }
                    for row in &mut copy.rows {
                        row.id = Uuid::new_v4().to_string();
                    }
                    self.workspace.pages.push(copy);
                    self.open_in_tab(new_id);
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
