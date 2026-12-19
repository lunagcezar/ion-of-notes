//! Pure rendering of the window chrome, sidebar, page, blocks, Library and
//! inline database.
//!
//! The facade keeps the public import point used by `ui::app`; each child
//! module owns one surface (SRP, spec-017). Render functions collect
//! `Command`s and never mutate app state directly.

mod chrome;
mod content;
mod database;
mod library;
mod sidebar;

pub use chrome::app_bar_left_width;
pub(crate) use chrome::{SIDEBAR_WIDTH, TITLE_BAR_HEIGHT, render_title_bar};
pub(crate) use chrome::{resize_window_from_edges, window_resize_target};
pub use chrome::{window_controls_rect, window_resize_direction};
pub(crate) use content::{ContentView, render_content, render_discussion};
pub use content::{block_toolbar_position, breadcrumb_chip};
pub use content::{index_cursors, selection_rects};
pub(crate) use sidebar::{SidebarView, render_sidebar};

pub(in crate::ui) use sidebar::{render_sidebar_customize, sidebar_icon_picker, sidebar_tab_icon};
