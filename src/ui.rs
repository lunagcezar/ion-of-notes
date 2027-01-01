//! Desktop window built with eframe/egui.
//!
//! The window is split by responsibility (SRP): `palette` owns colors, fonts
//! and theming, `constants` owns layout metrics, `icons` owns painting
//! primitives, `app` owns state and commands, `render` draws the chrome,
//! sidebar, page and blocks, `dialogs` draws floating windows, `switcher` owns
//! the shared search / new-tab window, and `page_icon` owns page-icon
//! customization. Every state change is collected as a `Command` and applied
//! through the `Client`, so the UI never mutates server state directly.

mod accessibility;
mod account;
mod account_operations;
mod ai_chat;
mod app;
mod apply;
mod autoscroll;
#[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
mod autostart;
mod block_ops;
mod block_selection;
mod calendar;
mod commands;
mod comment_submissions;
mod comments;
mod composer;
mod conflict_view;
mod constants;
mod cover;
mod crdt;
mod device_preferences;
mod dialogs;
mod e2ee;
mod edit_queue;
mod emoji_categories;
mod emoji_picker;
mod format;
mod icon_catalog;
mod icon_picker;
mod icons;
mod image_asset;
mod image_drop;
mod image_viewer;
mod imports;
mod input;
mod invite;
mod library_filter;
mod link_preview;
mod local_save;
mod media_operation;
#[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
mod native_launcher;
mod notifications;
mod page_icon;
mod palette;
mod people;
mod platform;
mod remote_worker;
mod render;
mod search_cache;
mod server_status;
mod settings;
mod settings_search;
mod sidebar_rows;
mod spellcheck;
mod switcher;
mod temporary_workspace;
mod transition;
mod undo;
mod video_viewer;
mod view;
#[cfg(all(feature = "desktop", target_os = "linux"))]
mod wayland_shortcuts;
mod widgets;
mod workspace_operation;

pub use ai_chat::{AiActionKind, AiApprovalMode};
pub use app::{EditorSaveState, IonOfNotesApp};
pub use block_ops::{
    backspace_target, block_outside_viewport, drop_index, estimate_block_height, split_index,
};
pub use block_selection::{
    BlockFormat, InlineAction, SelectAllStage, block_has_format, clear_text_format, common_kind,
    inline_action, mark_text_equation, reaction_counts, select_all_stage, set_text_color,
    set_text_link, text_color, text_has_format, text_has_link, text_is_equation,
    toggle_block_format, toggle_block_reaction, toggle_text_format, turn_into_kinds,
};
pub use block_selection::{
    block_drag_range, block_text_ranges, delete_block_text_range, delete_cross_block_ranges,
};
pub use calendar::calendar_days;
pub use commands::{PeekMode, frame_may_mutate};
pub use comment_submissions::{
    CommentSubmissionRegistry, CommentSubmissionRegistryStats, is_permanent_comment_error,
};
pub use comments::{
    CommentCache, CommentMark, InlineCommentView, InlineThreadView, PageCommentProjection,
    ReactionSummary, build_page_comments, comment_counts, comment_marks_by_block,
    comment_ranges_by_block, comment_ranges_for_block, discussion_for_comment,
    inline_comment_input, inline_threads, ordered_comments, page_comment_views,
    toggle_user_reaction,
};
pub use composer::composer_submits;
pub use cover::{cover_crop, drag_cover_focus};
pub use crdt::{CrdtRebasedEdit, CrdtResetRebase, CrdtSession};
pub use device_preferences::{DefaultDestination, DesktopLanding, SavedTabs, desktop_landing};
pub use dialogs::search_window::page_matches as search_page_matches;
pub use edit_queue::{
    CommitFailure, CommitOutcome, CommitPlan, MAX_PENDING_HOLD_SECS, PendingEdits,
    TYPING_DEBOUNCE_SECS, execute_plan, execute_plan_report, plan_for,
};
pub use emoji_categories::{EmojiCategory, category_for, localized_name};
pub use emoji_picker::emoji_variants;
pub use format::{
    DateStyle, DisplayTimeZone, format_number, format_timestamp, format_timestamp_at,
    format_timestamp_with,
};
pub use icon_catalog::{EMOJI, ICON_FONT_FAMILY, ICONS, catalog_matches, warmup_batch};
pub use icons::page_icon_letter;
pub use image_asset::{canonical_media_name, extension_allowed, validate_bytes};
pub use invite::{is_valid_email, member_name_from_email, parse_invite_emails};
pub use library_filter::{LibraryRow, library_outline, pages_for_view};
pub use palette::{
    Palette, block_menu_options, install_fonts, status_color, strong_font, tab_title,
};
pub use render::{
    app_bar_left_width, block_toolbar_position, breadcrumb_chip, index_cursors, selection_rects,
    window_controls_rect, window_resize_direction,
};
pub use search_cache::SearchCache;
pub use settings_search::{SettingsRow, rows_for, section_matches, settings_matches, visible_rows};
pub use sidebar_rows::{TreeRow, visible_tree_rows};
pub use spellcheck::mark_and_suggest;
pub use transition::DeparturePendingReason;
pub use undo::{UndoCapture, UndoEntry};
pub use widgets::checkbox;
