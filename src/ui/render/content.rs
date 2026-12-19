//! Content area: breadcrumbs, page header, editable blocks and the floating
//! controls.
//!
//! `render_content` is the single entry point; page, block and remote-cursor
//! rendering live in child modules (spec-049).

use std::sync::Arc;

use crate::server::realtime::Awareness;
use crate::ui::commands::BlockToolbarPanel;
use crate::ui::view::{SettingsView, SharingView, ViewState};

/// Narrow view consumed by the content renderer modules (spec-377).
#[derive(Clone)]
pub(crate) struct ContentView {
    pub(super) current_page: String,
    pub(super) image_move_pages: Vec<(String, String)>,
    pub(super) comments: Arc<crate::ui::comments::PageCommentProjection>,
    pub(super) remote_cursors: Arc<Vec<Awareness>>,
    pub(super) settings: SettingsView,
    pub(super) sharing: SharingView,
    pub(super) library_open: bool,
    pub(super) library_shared: Arc<std::collections::HashSet<String>>,
    pub(super) sidebar_open: bool,
    pub(super) slash_for: Option<String>,
    pub(super) slash_actions: bool,
    pub(super) slash_dismissed: Option<String>,
    pub(super) drag_from: Option<String>,
    pub(super) drag_to: Option<String>,
    pub(super) drag_before: bool,
    pub(super) focus_block: Option<String>,
    pub(super) focus_block_at_end: bool,
    pub(super) page_selection: Vec<String>,
    pub(super) block_text_selection: Option<crate::ui::block_selection::BlockTextSelection>,
    pub(super) block_toolbar_panel: Option<BlockToolbarPanel>,
    pub(super) inline_selection: Option<(String, usize, usize)>,
    pub(super) inline_link_input: String,
    pub(super) inline_comment_attachment: String,
    pub(super) inline_comment_status: Option<String>,
    pub(super) inline_comment_mention_open: bool,
    pub(super) inline_comment_input: String,
    pub(super) open_comment_block: Option<String>,
    pub(super) open_comment_focus: Option<String>,
    pub(super) hovered_comment: Option<String>,
    pub(super) page_comment_open: bool,
    pub(super) comment_input: String,
    pub(super) reply_to: Option<String>,
    pub(super) discussion_page: Option<String>,
    pub(super) lock_page: bool,
    pub(super) image_drop_slots: Vec<crate::ui::image_drop::ImageDropTarget>,
    pub(super) editing_comment: Option<(String, String)>,
    pub(super) child_page_draft: Option<crate::ui::app::ChildPageDraft>,
    pub(super) library_owner: String,
    pub(super) library_tab: String,
    pub(super) page_rename: Option<(String, String)>,
    pub(super) page_status: Option<String>,
    pub(super) peek_mode: crate::ui::commands::PeekMode,
    pub(super) peek_page: Option<String>,
}

impl From<&ViewState> for ContentView {
    fn from(view: &ViewState) -> Self {
        Self {
            current_page: view.current_page.clone(),
            image_move_pages: view.image_move_pages.clone(),
            comments: Arc::clone(&view.comments),
            remote_cursors: Arc::clone(&view.remote_cursors),
            settings: view.settings.clone(),
            sharing: view.sharing.clone(),
            library_open: view.library_open,
            library_shared: Arc::clone(&view.library_shared),
            sidebar_open: view.sidebar_open,
            slash_for: view.slash_for.clone(),
            slash_actions: view.slash_actions,
            slash_dismissed: view.slash_dismissed.clone(),
            drag_from: view.drag_from.clone(),
            drag_to: view.drag_to.clone(),
            drag_before: view.drag_before,
            focus_block: view.focus_block.clone(),
            focus_block_at_end: view.focus_block_at_end,
            page_selection: view.page_selection.clone(),
            block_text_selection: view.block_text_selection.clone(),
            block_toolbar_panel: view.block_toolbar_panel,
            inline_selection: view.inline_selection.clone(),
            inline_link_input: view.inline_link_input.clone(),
            inline_comment_attachment: view.inline_comment_attachment.clone(),
            inline_comment_status: view.inline_comment_status.clone(),
            inline_comment_mention_open: view.inline_comment_mention_open,
            inline_comment_input: view.inline_comment_input.clone(),
            open_comment_block: view.open_comment_block.clone(),
            open_comment_focus: view.open_comment_focus.clone(),
            hovered_comment: view.hovered_comment.clone(),
            page_comment_open: view.page_comment_open,
            comment_input: view.comment_input.clone(),
            reply_to: view.reply_to.clone(),
            discussion_page: view.discussion_page.clone(),
            lock_page: view.lock_page,
            image_drop_slots: view.image_drop_slots.clone(),
            editing_comment: view.editing_comment.clone(),
            child_page_draft: view.child_page_draft.clone(),
            library_owner: view.library_owner.clone(),
            library_tab: view.library_tab.clone(),
            page_rename: view.page_rename.clone(),
            page_status: view.page_status.clone(),
            peek_mode: view.peek_mode,
            peek_page: view.peek_page.clone(),
        }
    }
}
mod blocks;
mod cursors;
mod heights;
mod images;
mod page;
mod page_comments;
mod selection;
mod toolbar;

pub use cursors::{index_cursors, selection_rects};
pub use page::breadcrumb_chip;
pub(crate) use page::render_content;
pub(super) use page::render_page;
pub(crate) use page_comments::render_discussion;
pub use toolbar::block_toolbar_position;
