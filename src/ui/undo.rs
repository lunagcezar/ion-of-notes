//! Undo/redo entries that avoid cloning the whole workspace for typing
//! (spec-146, spec-183).
//!
//! A frame that edits one focused block keeps a patch for that block only.
//! Page patches cover title/metadata edits, and clicks, modal overlays and
//! keyboard commands still take a full snapshot because they can change page
//! order, the tree or other pages.

use crate::model::{Block, Page, Workspace};

/// What was captured before a frame rendered.
#[derive(Debug, Clone)]
pub enum UndoCapture {
    Snapshot(Box<Workspace>),
    Page {
        page_id: String,
        page: Option<Box<Page>>,
    },
    Block {
        page_id: String,
        block_id: String,
        block: Option<Box<Block>>,
    },
}

/// One reversible operation.
#[derive(Debug, Clone)]
pub enum UndoEntry {
    Snapshot(Box<Workspace>),
    Page {
        page_id: String,
        before: Option<Box<Page>>,
        after: Option<Box<Page>>,
    },
    Block {
        page_id: String,
        block_id: String,
        before: Option<Box<Block>>,
        after: Option<Box<Block>>,
    },
}

impl UndoEntry {
    /// Build the entry for a frame, or `None` when nothing changed.
    pub fn from_capture(capture: UndoCapture, workspace: &Workspace) -> Option<Self> {
        match capture {
            UndoCapture::Snapshot(before) => {
                (before.as_ref() != workspace).then_some(UndoEntry::Snapshot(before))
            }
            UndoCapture::Page { page_id, page } => {
                let after = workspace.page(&page_id).cloned().map(Box::new);
                (after != page).then_some(UndoEntry::Page {
                    page_id,
                    before: page,
                    after,
                })
            }
            UndoCapture::Block {
                page_id,
                block_id,
                block,
            } => {
                let after = workspace.block(&block_id).cloned().map(Box::new);
                (after != block).then_some(UndoEntry::Block {
                    page_id,
                    block_id,
                    before: block,
                    after,
                })
            }
        }
    }

    /// Apply the "before" side (undo).
    pub fn undo(&self, workspace: &mut Workspace) {
        match self {
            UndoEntry::Snapshot(before) => *workspace = (**before).clone(),
            UndoEntry::Page {
                page_id, before, ..
            } => restore_page(workspace, page_id, before),
            UndoEntry::Block {
                page_id,
                block_id,
                before,
                ..
            } => restore_block(workspace, page_id, block_id, before),
        }
        workspace.blocks_changed();
    }

    /// Apply the "after" side (redo).
    pub fn redo(&self, workspace: &mut Workspace) {
        match self {
            UndoEntry::Snapshot(after) => *workspace = (**after).clone(),
            UndoEntry::Page { page_id, after, .. } => restore_page(workspace, page_id, after),
            UndoEntry::Block {
                page_id,
                block_id,
                after,
                ..
            } => restore_block(workspace, page_id, block_id, after),
        }
        workspace.blocks_changed();
    }
}

fn restore_page(workspace: &mut Workspace, page_id: &str, page: &Option<Box<Page>>) {
    // Page patches are only recorded for edits that keep the page in place;
    // structural commands (delete/add/reorder) use a full snapshot.
    if let Some(page) = page
        && let Some(slot) = workspace.page_mut(page_id)
    {
        *slot = (**page).clone();
    }
}

fn restore_block(
    workspace: &mut Workspace,
    page_id: &str,
    block_id: &str,
    block: &Option<Box<Block>>,
) {
    if workspace.page(page_id).is_none() {
        return;
    }
    if let Some(block) = block
        && let Some(slot) = workspace.block_mut(block_id)
    {
        *slot = (**block).clone();
    }
}
