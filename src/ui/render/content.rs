//! Content area: breadcrumbs, page header, editable blocks and the floating
//! controls.
//!
//! `render_content` is the single entry point; page, block and remote-cursor
//! rendering live in child modules (spec-049).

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
