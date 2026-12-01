//! Content area: breadcrumbs, page header, editable blocks and the floating
//! controls.
//!
//! `render_content` is the single entry point; page, block and remote-cursor
//! rendering live in child modules (spec-049).

mod blocks;
mod cursors;
mod heights;
mod page;
mod toolbar;

pub use cursors::{index_cursors, selection_rects};
pub(crate) use page::render_content;
pub(crate) use page::render_discussion;
pub(super) use page::render_page;
