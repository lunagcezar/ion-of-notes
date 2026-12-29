//! The immutable view snapshot passed to the pure render modules.
//!
//! `ViewState` is built once per frame from `IonOfNotesApp`; render functions only
//! read it. Keeping the shape separate from the state machine keeps rendering
//! independent of command handling (SRP, spec-017).

use super::commands::{IconTab, PeekMode, SidebarMenu, WorkspaceDialogMode};
use crate::collab::{Access, Member, PageVersion};
use crate::model::{SearchResult, WorkspaceSummary};
use crate::server::realtime::Awareness;
use egui::Pos2;
use std::collections::HashSet;
use std::sync::Arc;

/// Search-specific presentation data.
#[derive(Clone)]
pub(super) struct SearchView {
    pub(super) open: bool,
    pub(super) query: String,
    pub(super) results: Arc<Vec<SearchResult>>,
    pub(super) title_only: bool,
    pub(super) created_by: Option<String>,
    pub(super) in_page: Option<String>,
    pub(super) has_comments: bool,
    pub(super) selected: usize,
}

/// Sharing-specific presentation data.
#[derive(Clone)]
pub(super) struct SharingView {
    pub(super) open: bool,
    pub(super) members: Arc<Vec<Member>>,
    pub(super) directory_status: super::people::DirectoryStatus,
    pub(super) invite_input: String,
    pub(super) invite_error: Option<String>,
    pub(super) invite_status: Option<String>,
    pub(super) general_access: Access,
    pub(super) e2ee_mode: bool,
    pub(super) e2ee_unlocked: bool,
    pub(super) e2ee_device_count: usize,
}

/// E2EE workspace lock, recovery and device presentation data.
#[derive(Clone)]
pub(super) struct E2eeView {
    pub(super) mode: crate::model::WorkspaceContentMode,
    pub(super) unlocked: bool,
    pub(super) recovery_key: Option<String>,
    pub(super) device_id: Option<String>,
    pub(super) device_public_key: Option<String>,
    pub(super) unlock_input: String,
    pub(super) pairing_request: String,
    pub(super) pending_setup: bool,
    pub(super) recovery_unlock: bool,
    pub(super) status: Option<String>,
    pub(super) error: Option<String>,
    pub(super) devices: Arc<Vec<crate::model::DeviceRecord>>,
    pub(super) device_trusted: bool,
    pub(super) member_id: String,
    pub(super) revoke_target: Option<String>,
    pub(super) revocation_impact: Option<crate::model::DeviceRevocationImpact>,
    pub(super) verifications: Arc<Vec<E2eeVerificationView>>,
}

/// One pending code-confirmed device verification shown in settings.
#[derive(Clone)]
pub(super) struct E2eeVerificationView {
    pub(super) challenge_id: String,
    pub(super) code: Option<String>,
    pub(super) target_confirmed: bool,
    pub(super) current_is_initiator: bool,
    pub(super) current_is_target: bool,
}

/// Borrowed projection used only by the AI assistant settings page.
pub(super) struct AiView<'a> {
    pub(super) provider: crate::ai_provider::AiProvider,
    pub(super) models: &'a [String],
    pub(super) answer: Option<&'a str>,
    pub(super) error: Option<&'a str>,
    pub(super) can_test: bool,
    pub(super) progress: Option<crate::ai_provider::AiProgress>,
    pub(super) status: &'a str,
    pub(super) checking: bool,
    pub(super) connected: bool,
    pub(super) endpoint: &'a str,
    pub(super) model: &'a str,
    pub(super) prefer_cli: bool,
}

impl<'a> From<&'a super::app::AiState> for AiView<'a> {
    fn from(ai: &'a super::app::AiState) -> Self {
        Self {
            provider: ai.provider,
            models: &ai.status.models,
            answer: ai.answer.as_deref(),
            error: ai.error.as_deref(),
            can_test: ai.can_test(),
            progress: ai.progress,
            status: &ai.status.label,
            checking: ai.checking,
            connected: ai.status.connected,
            endpoint: &ai.config.endpoint,
            model: &ai.config.model,
            prefer_cli: ai.config.prefer_cli,
        }
    }
}

/// Server login presentation data.
#[derive(Clone)]
pub(super) struct ServerView {
    pub(super) url: String,
    pub(super) active_url: Option<String>,
    pub(super) endpoint_count: usize,
    pub(super) email: String,
    pub(super) register: bool,
    pub(super) status: Option<String>,
    pub(super) connected: bool,
    pub(super) busy: bool,
    pub(super) account_operation: super::account_operations::AccountOperationView,
}

/// Settings dialog and preference presentation data.
#[derive(Clone)]
pub(super) struct SettingsView {
    pub(super) importing: bool,
    pub(super) imported_batches: Vec<usize>,
    pub(super) spelling: Arc<crate::spelling::SpellChecker>,
    pub(super) spelling_error: Option<String>,
    pub(super) dictionary_draft: Option<super::spellcheck::DictionaryDraft>,
    pub(super) account: super::account::AccountView,
    pub(super) people: super::people::PeopleState,
    pub(super) roster_role: Option<crate::collab::Role>,
    pub(super) device: super::device_preferences::DevicePreferences,
    pub(super) open: bool,
    pub(super) page: String,
    pub(super) query: String,
    pub(super) status: Option<String>,
    pub(super) number_format: crate::model::NumberFormat,
    pub(super) time_format: crate::model::TimeFormat,
    pub(super) appearance: crate::model::PageAppearance,
    pub(super) database_display: super::commands::DatabaseDisplay,
}

impl SettingsView {
    pub(super) fn timestamp(&self, value: &str) -> String {
        super::format::format_timestamp_with(
            value,
            self.time_format,
            self.device.date_style,
            self.device.time_zone.clone(),
        )
    }
}

pub(super) struct ChromeView<'a> {
    pub(super) active_tab: usize,
    pub(super) inbox_unread: usize,
    pub(super) library_open: bool,
    pub(super) auto_hide_tabs: bool,
    pub(super) tabs: &'a [String],
}

impl<'a> From<&'a ViewState> for ChromeView<'a> {
    fn from(view: &'a ViewState) -> Self {
        Self {
            active_tab: view.active_tab,
            inbox_unread: view.inbox_unread,
            library_open: view.library_open,
            auto_hide_tabs: view.settings.device.auto_hide_tabs,
            tabs: &view.tabs,
        }
    }
}

/// A snapshot of non-workspace app state passed to pure render functions.
#[derive(Clone)]
pub(super) struct ViewState {
    pub(super) current_page: String,
    pub(super) image_drop_slots: Vec<super::image_drop::ImageDropTarget>,
    pub(super) image_move_pages: Vec<(String, String)>,
    /// Cached threads, counters, marks and page-level rows for `current_page`.
    pub(super) comments: Arc<super::comments::PageCommentProjection>,
    /// Cached flattened sidebar rows.
    pub(super) tree_rows: Arc<Vec<super::sidebar_rows::TreeRow>>,
    pub(super) page_icon: String,
    pub(super) remote_cursors: Arc<Vec<Awareness>>,
    pub(super) server: ServerView,
    pub(super) tabs: Vec<String>,
    pub(super) active_tab: usize,
    pub(super) sidebar_open: bool,
    pub(super) search: SearchView,
    pub(super) settings: SettingsView,
    pub(super) onboarding_open: bool,
    pub(super) templates_open: bool,
    pub(super) library_open: bool,
    pub(super) library_tab: String,
    pub(super) peek_page: Option<String>,
    pub(super) child_page_draft: Option<super::app::ChildPageDraft>,
    pub(super) peek_mode: PeekMode,
    pub(super) page_rename: Option<(String, String)>,
    pub(super) library_shared: Arc<HashSet<String>>,
    pub(super) library_owner: String,
    pub(super) sharing: SharingView,
    pub(super) e2ee: E2eeView,
    pub(super) workspace_create_e2ee: bool,
    pub(super) inbox_open: bool,
    pub(super) inbox_unread: usize,
    pub(super) slash_for: Option<String>,
    pub(super) slash_actions: bool,
    pub(super) slash_pos: Pos2,
    pub(super) slash_query: String,
    pub(super) slash_dismissed: Option<String>,
    pub(super) sidebar_customize: bool,
    pub(super) sidebar_menu: Option<SidebarMenu>,
    pub(super) sidebar_preset: Option<crate::model::SidebarPreset>,
    pub(super) sidebar_layout: crate::model::SidebarLayout,
    pub(super) workspaces: Vec<WorkspaceSummary>,
    pub(super) workspace_dialog: Option<WorkspaceDialogMode>,
    pub(super) workspace_name: String,
    pub(super) workspace_icon: String,
    pub(super) workspace_icon_asset: Option<std::sync::Arc<crate::model::ImageAsset>>,
    pub(super) custom_templates: Vec<crate::model::CustomTemplate>,
    pub(super) new_tab_open: bool,
    pub(super) new_tab_query: String,
    pub(super) new_tab_selected: usize,
    pub(super) shortcuts_open: bool,
    pub(super) highlight_pane: bool,
    pub(super) filters: bool,
    pub(super) icon_picker_open: bool,
    pub(super) icon_picker_tab: IconTab,
    pub(super) icon_picker_query: String,
    pub(super) icon_category: super::emoji_categories::EmojiCategory,
    pub(super) icon_recent: Vec<String>,
    pub(super) custom_emoji_open: bool,
    pub(super) custom_emoji_name: String,
    pub(super) custom_emoji_source: String,
    pub(super) custom_emoji_status: Option<String>,
    pub(super) upload_source: String,
    pub(super) upload_status: Option<String>,
    pub(super) discussion_page: Option<String>,
    pub(super) editing_comment: Option<(String, String)>,
    pub(super) open_comment_block: Option<String>,
    pub(super) open_comment_focus: Option<String>,
    pub(super) hovered_comment: Option<String>,
    pub(super) page_comment_open: bool,
    pub(super) page_actions_open: bool,
    pub(super) page_status: Option<String>,
    pub(super) comment_input: String,
    pub(super) reply_to: Option<String>,
    pub(super) inline_comment_input: String,
    pub(super) version_history_open: bool,
    pub(super) versions: Arc<Vec<PageVersion>>,
    pub(super) version_selected: usize,
    pub(super) available_offline: bool,
    pub(super) lock_page: bool,
    pub(super) workspace_menu_open: bool,
    pub(super) app_menu_open: bool,
    pub(super) compose_menu_open: bool,
    pub(super) grid_menu_open: bool,
    pub(super) drag_from: Option<String>,
    pub(super) drag_to: Option<String>,
    pub(super) drag_before: bool,
    pub(super) focus_block: Option<String>,
    pub(super) focus_block_at_end: bool,
    pub(super) page_selection: Vec<String>,
    pub(super) block_text_selection: Option<super::block_selection::BlockTextSelection>,
    pub(super) block_toolbar_panel: Option<super::commands::BlockToolbarPanel>,
    pub(super) inline_link_input: String,
    pub(super) inline_selection: Option<(String, usize, usize)>,
    pub(super) inline_comment_attachment: String,
    pub(super) inline_comment_status: Option<String>,
    pub(super) inline_comment_mention_open: bool,
}
