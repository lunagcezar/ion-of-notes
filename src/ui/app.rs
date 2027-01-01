//! Application state, command handling, and the eframe::App implementation.
//! This module owns the state machine; drawing lives in `render` and `dialogs`.
//!
//! Keyboard input is translated by the pure `shortcuts` table into `Action`s
//! and then into `Command`s, so every shortcut follows the same client-bound
//! path as a mouse click. The AI assistant runs through the `ollama` adapter
//! on a background thread; the window only polls a shared result slot.

use crate::ai_provider::{AiProbe, AiProgress, AiProvider};
use crate::app;
use crate::client::Client;
use crate::collab::{Access, Member, PageVersion, Role, general_access};
use crate::model::Comment;
use crate::model::{NumberFormat, SearchResult, TimeFormat, Workspace};
use crate::ollama::OllamaConfig;
use crate::screenshot;
use crate::server::realtime::{Awareness, ServerMessage};
use egui::Pos2;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::crdt::CrdtSession;
use super::dialogs::{
    render_app_menu, render_compose_menu, render_grid_menu, render_inbox, render_new_tab,
    render_onboarding, render_page_actions, render_search, render_settings, render_share,
    render_shortcuts, render_sidebar_menu, render_slash, render_templates, render_version_history,
    render_workspace_dialog, render_workspace_menu,
};
use super::e2ee::E2eeState;
use super::edit_queue::PendingEdits;
use super::page_icon::render_icon_picker;
use super::palette::{Palette, apply_theme};
use super::render::{
    SIDEBAR_WIDTH, TITLE_BAR_HEIGHT, render_content, render_sidebar, render_title_bar,
};
use super::search_cache::SearchCache;
use super::settings::SettingsState;

pub(super) use super::commands::{
    BlockToolbarPanel, Command, IconTab, NewTabChoice, PeekMode, SidebarMenu, WorkspaceDialogMode,
    frame_may_mutate,
};
use super::input::collect_shortcuts;
pub(super) use super::view::ViewState;

use crate::app::desktop_session::{
    DesktopCatalog, DesktopSession, DesktopSessionHandles, DesktopStorageMode, ServerConnection,
    SessionOwnership,
};

pub(super) type ServerConnectResult = Result<ServerConnection, String>;
pub(super) type ServerSlot = Arc<Mutex<Option<ServerConnectResult>>>;

/// Search-owned application state.
pub(super) struct SearchState {
    pub open: bool,
    pub query: String,
    pub results: Arc<Vec<SearchResult>>,
    pub title_only: bool,
    pub created_by: Option<String>,
    pub in_page: Option<String>,
    pub has_comments: bool,
    pub cache: SearchCache,
    pub selected: usize,
}

/// Sharing and invite-owned application state.
pub(super) struct SharingState {
    pub open: bool,
    pub members: Arc<Vec<Member>>,
    pub directory_status: super::people::DirectoryStatus,
    pub general_access_page: Option<String>,
    pub invite_input: String,
    pub invite_role: Role,
    pub invite_message: String,
    pub invite_error: Option<String>,
    pub invite_status: Option<String>,
    pub general_access: Access,
}

/// CRDT, realtime and awareness state.
pub(super) struct CollaborationState {
    pub crdt: CrdtSession,
    pub page: String,
    pub receiver: Option<tokio::sync::broadcast::Receiver<ServerMessage>>,
    pub remote_awareness: Arc<Vec<Awareness>>,
    pub session: String,
    pub color: String,
    pub last_awareness: Option<(String, usize, Option<usize>)>,
}

/// A title awaiting confirmation before a child page is created.
#[derive(Clone)]
pub(super) struct ChildPageDraft {
    pub parent: String,
    pub creating: bool,
}

/// AI assistant configuration, probe status, and current answer.
pub(super) struct AiState {
    pub config: OllamaConfig,
    pub provider: AiProvider,
    pub other_configs: std::collections::BTreeMap<AiProvider, OllamaConfig>,
    pub status: AiProbe,
    pub checking: bool,
    pub status_slot: Arc<Mutex<Option<AiProbe>>>,
    pub answer: Option<String>,
    pub error: Option<String>,
    pub progress: Option<AiProgress>,
    pub events: Option<std::sync::mpsc::Receiver<AiEvent>>,
}

pub(super) enum AiEvent {
    Progress(AiProgress),
    Complete(Result<String, String>),
}

impl AiState {
    pub fn can_test(&self) -> bool {
        !self.checking && self.events.is_none() && self.status.can_generate(&self.config.model)
    }

    pub fn clear_result(&mut self) {
        self.events = None;
        self.progress = None;
        self.answer = None;
        self.error = None;
    }
}

/// Server login state.
pub(super) struct ServerState {
    pub url: String,
    pub active_url: Option<String>,
    pub email: String,
    pub register: bool,
    pub credentials: ServerCredentials,
    pub status: Option<super::server_status::ServerStatus>,
    pub connected: bool,
    pub busy: bool,
    pub slot: ServerSlot,
    pub account_operations: super::account_operations::AccountOperations,
}

#[derive(Default)]
pub(super) struct ServerCredentials {
    pub password: String,
    pub invite_token: String,
    pub current_password: String,
    pub new_password: String,
    pub confirm_password: String,
    pub reset_email: String,
    pub reset_password: String,
}

/// Background remote request state (spec-108).
pub(super) struct RemoteState {
    pub worker: Option<super::remote_worker::RemoteWorker>,
    pub saves_in_flight: usize,
    pub replace_in_flight: bool,
    pub crdt_sync_in_flight: Option<String>,
    pub crdt_updates_in_flight: usize,
    /// Set while a structural/property CRDT commit is in flight so its
    /// optimistic baseline can be restored if the request fails (spec 0679).
    pub crdt_commit_in_flight: bool,
    pub crdt_commit_baseline: Option<Workspace>,
    /// A page PATCH succeeded but its confirmation snapshot still needs a retry
    /// (spec 0779).
    pub workspace_confirmation_pending: bool,
    pub workspace_fetch_in_flight: bool,
    /// Last collaboration cursor received in an incremental confirmation
    /// (spec 0809).
    pub confirmation_cursor: Option<u64>,
}

impl RemoteState {
    /// Spawn a worker when the transport is remote; local mode stays synchronous.
    pub(super) fn for_client(client: &Client<app::DesktopApi>) -> Self {
        let worker = client
            .api()
            .detached_remote_client()
            .map(super::remote_worker::RemoteWorker::spawn);
        Self {
            worker,
            saves_in_flight: 0,
            replace_in_flight: false,
            crdt_sync_in_flight: None,
            crdt_updates_in_flight: 0,
            crdt_commit_in_flight: false,
            crdt_commit_baseline: None,
            workspace_confirmation_pending: false,
            workspace_fetch_in_flight: false,
            confirmation_cursor: None,
        }
    }

    /// True when the worker is active.
    pub(super) fn is_remote(&self) -> bool {
        self.worker.is_some()
    }
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            results: Arc::new(Vec::new()),
            title_only: false,
            created_by: None,
            in_page: None,
            has_comments: false,
            cache: SearchCache::default(),
            selected: 0,
        }
    }
}

/// Coarse editor save lifecycle used to suspend autosave while conflicts or
/// recovery require explicit user action (spec 0799).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorSaveState {
    Clean,
    Dirty,
    Saving,
    ConfirmationPending,
    Conflicted,
    RecoveryRequired,
}

pub struct IonOfNotesApp {
    #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
    pub(super) launcher: Option<super::native_launcher::NativeLauncher>,
    #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
    pub(super) launcher_panel: Option<super::native_launcher::LauncherWindow>,
    pub(super) session: SessionOwnership,
    pub(super) workspace: Workspace,
    pub(super) last_committed: Workspace,
    pub(super) pending_edits: PendingEdits,
    /// Cached page comment projection (threads, counts, marks and page rows).
    /// Invalidated by text/structure/comment mutations (spec-182).
    pub(super) comments: std::cell::RefCell<crate::ui::comments::CommentCache>,
    /// Cached flattened sidebar rows (spec-182).
    pub(super) sidebar_rows: std::cell::RefCell<super::sidebar_rows::SidebarCache>,
    pub(super) current_page: String,
    pub(super) tabs: Vec<String>,
    pub(super) active_tab: usize,
    pub(super) remote_navigation_scope: Option<String>,
    pub(super) restore_remote_tabs: bool,
    pub(super) ai_chat: super::ai_chat::AiChat,
    pub(super) closed_tabs: Vec<String>,
    pub(super) sidebar_open: bool,
    pub(super) expanded: Arc<HashSet<String>>,
    pub(super) search: SearchState,
    pub(super) settings: SettingsState,
    pub(super) account: super::account::AccountController,
    pub(super) notifications: super::notifications::Notifications,
    pub(super) onboarding_open: bool,
    pub(super) first_run_setup: bool,
    pub(super) sign_in_step: super::commands::SignInStep,
    pub(super) templates_open: bool,
    pub(super) library_open: bool,
    pub(super) library_tab: String,
    pub(super) peek_page: Option<String>,
    pub(super) child_page_draft: Option<ChildPageDraft>,
    pub(super) peek_mode: PeekMode,
    pub(super) page_rename: Option<(String, String)>,
    pub(super) library_shared: Arc<HashSet<String>>,
    pub(super) library_owner: String,
    pub(super) sharing: SharingState,
    pub(super) e2ee: E2eeState,
    pub(super) e2ee_store: Arc<dyn crate::credential_store::CredentialStore>,
    pub(super) workspace_create_e2ee: bool,
    pub(super) inbox_open: bool,
    pub(super) nav_history: Vec<String>,
    pub(super) nav_pos: usize,
    pub(super) slash_for: Option<String>,
    pub(super) slash_actions: bool,
    pub(super) slash_pos: Pos2,
    pub(super) slash_query: String,
    pub(super) slash_dismissed: Option<String>,
    pub(super) sidebar_customize: bool,
    pub(super) sidebar_preset: Option<crate::model::SidebarPreset>,
    pub(super) sidebar_menu: Option<SidebarMenu>,
    pub(super) pending_reload: bool,
    /// Source page id for a duplicate requested before pending edits were
    /// confirmed on the server (spec 0780).
    pub(super) pending_duplicate_page: Option<String>,
    /// Shared three-way confirmation/conflict controller (spec 0785).
    pub(super) confirmation: crate::model::ConfirmationController,
    /// Shared recovery/edit lifecycle controller (spec 0830).
    pub(super) editing_cycle: crate::model::EditingCycle,
    /// Conventional conflict comparison/confirmation UI state (spec 0827).
    pub(super) conflict_compare: bool,
    pub(super) conflict_confirm_remote: bool,
    #[cfg(debug_assertions)]
    gallery: Option<super::dialogs::ComponentGallery>,
    pub(super) screenshot: Option<PathBuf>,
    pub(super) frames: u32,
    pub(super) screenshot_requested: bool,
    pub(super) screenshot_done: Arc<AtomicBool>,
    // "Open in new tab…" switcher.
    pub(super) new_tab_open: bool,
    pub(super) new_tab_query: String,
    pub(super) new_tab_selected: usize,
    // AI assistant.
    pub(super) ai: AiState,
    // Help / window.
    pub(super) shortcuts_open: bool,
    pub(super) fullscreen: bool,
    pub(super) undo_stack: Vec<super::undo::UndoEntry>,
    pub(super) redo_stack: Vec<super::undo::UndoEntry>,
    /// Time of the last undo snapshot; continuous typing is grouped into one
    /// entry instead of cloning the workspace on every key (spec-141).
    pub(super) undo_snapshot_at: f64,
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
    pub(super) custom_emoji_pending: Option<super::image_asset::ValidatedImage>,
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
    pub(super) saves: super::local_save::SessionSaves,
    pub(super) comment_input: String,
    pub(super) reply_to: Option<String>,
    pub(super) inline_comment_block: Option<String>,
    pub(super) inline_comment_input: String,
    pub(super) version_history_open: bool,
    pub(super) versions: Arc<Vec<PageVersion>>,
    pub(super) version_selected: usize,
    pub(super) workspace_menu_open: bool,
    pub(super) app_menu_open: bool,
    pub(super) compose_menu_open: bool,
    pub(super) desktop_session: DesktopSession,
    pub(super) storage_mode: DesktopStorageMode,
    pub(super) recovery_baseline: Option<Workspace>,
    pub(super) recovery_message: Option<String>,
    pub(super) workspace_dialog: Option<WorkspaceDialogMode>,
    pub(super) workspace_name: String,
    pub(super) workspace_icon: String,
    pub(super) workspace_icon_asset: Option<Arc<crate::model::ImageAsset>>,
    pub(super) grid_menu_open: bool,
    pub(super) drag_from: Option<String>,
    pub(super) drag_to: Option<String>,
    pub(super) drag_before: bool,
    pub(super) focus_block: Option<String>,
    pub(super) focus_block_at_end: bool,
    pub(super) page_selection: Vec<String>,
    pub(super) block_text_selection: Option<super::block_selection::BlockTextSelection>,
    /// One open selection-toolbar panel (spec-158).
    pub(super) block_toolbar_panel: Option<BlockToolbarPanel>,
    pub(super) inline_link_input: String,
    pub(super) inline_selection: Option<(String, usize, usize)>,
    pub(super) inline_comment_attachment: String,
    pub(super) inline_comment_status: Option<String>,
    /// Composite comment submissions retained across failed/uncertain retries
    /// keyed by workspace/page/input/attachment intent (spec 0759).
    pub(super) comment_submissions: super::comment_submissions::CommentSubmissionRegistry,
    pub(super) inline_comment_mention_open: bool,
    /// Preview hook: select this block's text on the first frame.
    pub(super) demo_text_selection: Option<String>,
    // Real-time CRDT and awareness.
    pub(super) collaboration: CollaborationState,
    // Background remote requests (spec-108).
    pub(super) remote: RemoteState,
    /// CRDT updates that could not enter the remote worker queue yet
    /// (spec-141). They are retried from the UI loop, never by blocking it.
    pub(super) shutdown: super::transition::Shutdown,
    pub(super) pending_crdt: Vec<(String, String, String, Vec<u8>, u64)>,
    pub(super) pending_image_drops: std::collections::VecDeque<super::image_drop::ImageDropJob>,
    pub(super) image_viewer: Option<super::image_viewer::ImageViewer>,
    pub(super) video_viewer: Option<super::video_viewer::VideoViewer>,
    pub(super) video_job: Option<super::media_operation::VideoJob>,
    // Server login/settings.
    pub(super) server: ServerState,
}

impl IonOfNotesApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> Self {
        Self::with_desktop_session(cc, screenshot, DesktopSession::default())
    }

    pub fn with_desktop_session(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        desktop_session: DesktopSession,
    ) -> Self {
        #[cfg(debug_assertions)]
        if std::env::var("ION_OF_NOTES_SHOW").as_deref() == Ok("component-gallery") {
            let (client, workspace, catalog) = app::fallback_desktop();
            let mut app = Self::with_storage(
                cc,
                screenshot,
                client,
                workspace,
                Some(catalog),
                None,
                Arc::new(app::desktop_session::JsonCatalogWriter),
                DesktopStorageMode::Temporary {
                    reason: "Component gallery".into(),
                    can_start_new_profile: false,
                },
            );
            app.show_component_gallery();
            return app;
        }
        let first_run_preview = std::env::var("ION_OF_NOTES_SHOW").as_deref() == Ok("first-run");
        if screenshot.is_none() {
            desktop_session.start_media_cleanup();
        }
        let first_run_setup =
            (screenshot.is_none() || first_run_preview) && desktop_session.is_new_profile();
        let (client, workspace, catalog, catalog_path, storage_mode) = if first_run_setup {
            let (client, workspace, catalog) = app::fallback_desktop();
            (
                client,
                workspace,
                catalog,
                None,
                DesktopStorageMode::Temporary {
                    reason: crate::i18n::t("startup_temporary_description"),
                    can_start_new_profile: false,
                },
            )
        } else {
            let local = desktop_session.open_local();
            let mode = local.storage_mode();
            (
                local.client,
                local.workspace,
                local.catalog,
                local.catalog_path,
                mode,
            )
        };
        let mut app = Self::with_storage(
            cc,
            screenshot,
            client,
            workspace,
            Some(catalog),
            catalog_path,
            Arc::new(app::desktop_session::JsonCatalogWriter),
            storage_mode,
        );
        app.desktop_session = desktop_session;
        app.first_run_setup = first_run_setup;
        if app.screenshot.is_some()
            && std::env::var("ION_OF_NOTES_SHOW").as_deref() == Ok("video-viewer")
        {
            app.open_video_viewer();
        }
        app
    }

    /// Use another profile adapter for subsequent recovery and reopen actions.
    pub fn set_desktop_session(&mut self, desktop_session: DesktopSession) {
        self.desktop_session = desktop_session;
    }

    /// Inject the credential store used by E2EE key/recovery UI (tests and hosts).
    pub fn set_e2ee_credential_store(
        &mut self,
        store: Arc<dyn crate::credential_store::CredentialStore>,
    ) {
        self.e2ee_store = store;
        let member_id = self.current_member_id();
        self.e2ee
            .reset_for_workspace(&self.workspace, &member_id, self.e2ee_store.as_ref());
    }

    /// Whether the active workspace uses end-to-end encryption.
    pub fn workspace_is_encrypted(&self) -> bool {
        self.workspace.settings.content_mode == crate::model::WorkspaceContentMode::E2ee
    }

    /// Whether an initial or incremental remote CRDT sync is still in flight.
    pub fn remote_crdt_syncing(&self) -> bool {
        self.remote.crdt_sync_in_flight.is_some()
    }

    /// Open Settings → Encryption (used by the share dialog and tests).
    pub fn open_encryption_settings(&mut self) {
        self.settings.open = true;
        self.settings.page = "Encryption".to_string();
        self.settings.query.clear();
        self.settings.status = None;
        self.refresh_e2ee_devices();
    }

    /// Open the isolated design-system examples in development builds.
    #[cfg(debug_assertions)]
    pub fn show_component_gallery(&mut self) {
        self.gallery = Some(super::dialogs::ComponentGallery::new(self.settings.dark));
    }

    /// Open the Server settings page with a prefilled URL (startup prompt).
    pub fn open_server_login(&mut self, server: String) {
        self.invalidate_connection_request();
        self.server.url = server;
        self.server.active_url = None;
        self.settings.open = true;
        self.settings.page = "Server".to_string();
        self.server.status = Some(super::server_status::ServerStatus::LoginRequired);
    }

    /// Mark the current transport as a connected remote server.
    pub fn mark_server_connected(&mut self, server: String) {
        self.invalidate_connection_request();
        self.server.url = server.clone();
        self.server.active_url = Some(server.clone());
        self.server.connected = true;
        self.server.status = Some(super::server_status::ServerStatus::Connected(server));
    }

    pub fn with_client(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        client: Client<app::DesktopApi>,
        workspace: Workspace,
    ) -> Self {
        Self::with_client_catalog(cc, screenshot, client, workspace, None, None)
    }

    pub fn with_client_catalog(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        client: Client<app::DesktopApi>,
        workspace: Workspace,
        catalog: Option<crate::model::WorkspaceCatalog>,
        catalog_path: Option<PathBuf>,
    ) -> Self {
        Self::with_client_catalog_writer(
            cc,
            screenshot,
            client,
            workspace,
            catalog,
            catalog_path,
            Arc::new(app::desktop_session::JsonCatalogWriter),
        )
    }

    /// Open the desktop with an injected catalog writer for deterministic tests.
    pub fn with_client_catalog_writer(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        client: Client<app::DesktopApi>,
        workspace: Workspace,
        catalog: Option<crate::model::WorkspaceCatalog>,
        catalog_path: Option<PathBuf>,
        catalog_writer: Arc<dyn app::desktop_session::CatalogWriter>,
    ) -> Self {
        let storage_mode = match client.api() {
            app::DesktopApi::Local(_) => DesktopStorageMode::Persistent,
            app::DesktopApi::Remote(_) => DesktopStorageMode::Remote,
        };
        Self::with_storage(
            cc,
            screenshot,
            client,
            workspace,
            catalog,
            catalog_path,
            catalog_writer,
            storage_mode,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn with_storage(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        mut client: Client<app::DesktopApi>,
        mut workspace: Workspace,
        catalog: Option<crate::model::WorkspaceCatalog>,
        catalog_path: Option<PathBuf>,
        catalog_writer: Arc<dyn app::desktop_session::CatalogWriter>,
        storage_mode: DesktopStorageMode,
    ) -> Self {
        let mut device = if screenshot.is_some() {
            super::device_preferences::DevicePreferences::default()
        } else {
            super::device_preferences::DevicePreferences::load()
        };
        let initial_locale =
            std::env::var("ION_OF_NOTES_LOCALE").unwrap_or_else(|_| device.language.clone());
        crate::i18n::set_locale(&initial_locale);
        let language = crate::i18n::current_locale();
        device.language = language.clone();
        device.dictionaries.migrate_default_for_language(&language);
        if storage_mode == DesktopStorageMode::Persistent {
            DesktopSession::prepare(&mut client);
        }
        workspace.ensure_inline_databases();
        let initial_key = matches!(storage_mode, DesktopStorageMode::Persistent)
            .then_some(workspace.settings.id.as_str());
        let mut landing = device.landing(&workspace, None, true, initial_key);
        let current_page = landing
            .pages
            .get(landing.active)
            .cloned()
            .unwrap_or_default();
        let dark = device.theme.is_dark(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, dark, device.high_contrast);
        // A harmless demo hook: with ION_OF_NOTES_SHOW set, one of the opened
        // states from the reference pictures is shown on startup. Normal runs
        // (and the rebuild check) never set it.
        let demo = std::env::var("ION_OF_NOTES_SHOW").unwrap_or_default();
        if demo == "settings-12h" {
            workspace.settings.time_format = TimeFormat::Hour12;
        }
        if demo == "settings-comma" {
            workspace.settings.number_format = NumberFormat::CommaThousands;
        }
        if demo == "app-menu-view" {
            cc.egui_ctx.data_mut(|data| {
                data.insert_temp(egui::Id::unique("app_menu_active"), 2_usize);
            });
        }
        let sidebar_customize = matches!(
            demo.as_str(),
            "customize-sidebar"
                | "customize-shortcut"
                | "customize-section"
                | "customize-row-settings"
        );
        if sidebar_customize {
            workspace.settings.sidebar_layout.initialize_shortcuts();
        }
        if demo == "customize-section" {
            workspace
                .settings
                .sidebar_layout
                .add_section("Shortcuts", crate::model::SidebarSectionSource::Custom);
            if let Some(page) = workspace.pages.first() {
                let id = page.id.clone();
                let title = page.title.clone();
                workspace.settings.sidebar_layout.add_shortcut(&id, &title);
            }
        }
        if demo == "empty-block"
            && let Some(page) = workspace.page_mut("p-home")
        {
            page.blocks = vec![crate::model::Block::new(
                "empty-block",
                crate::model::BlockKind::Paragraph,
                "",
            )];
        }
        let demo_current_page = if demo == "tasks" {
            workspace
                .page("p-tasks")
                .map(|p| p.id.clone())
                .unwrap_or_else(|| current_page.clone())
        } else if demo == "subpages" {
            workspace
                .page("p-projects")
                .map(|p| p.id.clone())
                .unwrap_or_else(|| current_page.clone())
        } else if demo.starts_with("selection")
            && workspace
                .page("p-start")
                .is_some_and(|page| !page.blocks.is_empty())
        {
            // Selection previews need a page with text even when the person
            // deleted the blocks on Home while testing.
            "p-start".to_string()
        } else {
            current_page.clone()
        };
        let (share_members, share_general_access, library_shared, library_owner) =
            if matches!(client.api(), crate::app::DesktopApi::Local(_))
                && matches!(demo.as_str(), "share" | "library" | "settings-people")
            {
                let members = client.list_members().unwrap_or_default();
                let shares = client
                    .list_shares(Some(&demo_current_page))
                    .unwrap_or_default();
                let all_shares = if demo == "library" {
                    client.list_shares(None).unwrap_or_default()
                } else {
                    shares.clone()
                };
                let shared: HashSet<String> = all_shares
                    .iter()
                    .filter(|share| share.page_id != "*")
                    .map(|share| share.page_id.clone())
                    .collect();
                let owner = members
                    .iter()
                    .find(|member| member.role == Role::Owner)
                    .map(|member| member.name.clone())
                    .unwrap_or_else(|| "Local workspace".to_string());
                (
                    Arc::new(members),
                    general_access(&shares, &demo_current_page),
                    Arc::new(shared),
                    owner,
                )
            } else {
                (
                    Arc::new(Vec::new()),
                    Access::None,
                    Arc::new(match client.api() {
                        crate::app::DesktopApi::Local(_) => client
                            .list_shares(None)
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|share| share.page_id != "*" && share.access != Access::None)
                            .map(|share| share.page_id)
                            .collect(),
                        crate::app::DesktopApi::Remote(_) => HashSet::new(),
                    }),
                    "Local workspace".to_string(),
                )
            };
        if (demo == "discussions" || demo == "discussion")
            && let Some(page) = workspace.page_mut("p-home")
        {
            page.show_toc = true;
            page.discussions = true;
            page.inline_comments = true;
            page.comments.push(Comment::new(
                "demo-comment",
                "Local user",
                "This page looks good.",
                "Nov 08, 2026 10:00",
            ));
            page.comments.push(Comment::reply(
                "demo-comment",
                "demo-reply",
                "Alex",
                "Agreed — the outline is easy to scan.",
                "Nov 08, 2026 10:05",
            ));
            if let Some(comment) = page.comments.first_mut() {
                comment.reactions.push(crate::model::BlockReaction {
                    emoji: "❤️".to_string(),
                    start: 0,
                    end: 0,
                    created_by: Some("Local user".to_string()),
                });
                comment.reactions.push(crate::model::BlockReaction {
                    emoji: "❤️".to_string(),
                    start: 0,
                    end: 0,
                    created_by: Some("Alex".to_string()),
                });
            }
        }
        if demo == "block-comments" {
            if let Some(page) = workspace.page_mut("p-home") {
                page.inline_comments = true;
            }
            workspace.comments.push(crate::model::CommentDto {
                object: "comment".to_string(),
                id: "demo-inline-comment".to_string(),
                parent: crate::model::ParentDto::Block {
                    block_id: "h1".to_string(),
                },
                discussion_id: "demo-inline-discussion".to_string(),
                property_id: None,
                anchor: Some(crate::model::CommentAnchor {
                    block_id: "h1".to_string(),
                    start: 0,
                    end: 4,
                    ranges: vec![
                        crate::model::CommentRange {
                            block_id: "h1".to_string(),
                            start: 0,
                            end: 4,
                        },
                        crate::model::CommentRange {
                            block_id: "h2".to_string(),
                            start: 0,
                            end: 4,
                        },
                    ],
                }),
                created_time: "Nov 30, 2026 10:00".to_string(),
                last_edited_time: "Nov 30, 2026 10:00".to_string(),
                created_by: crate::model::UserRef::new("m-owner"),
                rich_text: vec![crate::model::RichText::text("Cross-block note")],
                attachments: Vec::new(),
                display_name: Some(crate::model::CommentDisplayNameDto {
                    r#type: "user".to_string(),
                    resolved_name: "Workspace Owner".to_string(),
                }),
                has_pending_attachments: false,
                resolved: false,
                read: false,
                muted: false,
                reactions: Vec::new(),
            });
        }
        let nav_history = vec![demo_current_page.clone()];
        let slash_block = if demo == "slash" {
            workspace
                .page(&demo_current_page)
                .and_then(|page| page.blocks.first())
                .map(|block| block.id.clone())
        } else {
            None
        };
        let page_selection = if demo == "selection" {
            workspace
                .page(&demo_current_page)
                .map(|page| page.blocks.iter().map(|b| b.id.clone()).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let demo_with_text_selection = demo.starts_with("selection-text")
            || matches!(
                demo.as_str(),
                "selection-comment" | "selection-react" | "selection-more"
            );
        let demo_text_selection = if demo_with_text_selection {
            workspace.page(&demo_current_page).and_then(|page| {
                page.blocks
                    .iter()
                    .find(|block| !block.text.trim().is_empty())
                    .map(|block| block.id.clone())
            })
        } else {
            None
        };
        if let Some(block_id) = demo_text_selection.clone()
            && let Some(block) = workspace
                .pages
                .iter_mut()
                .flat_map(|page| page.blocks.iter_mut())
                .find(|block| block.id == block_id)
        {
            let len = block.text.chars().count();
            match demo.as_str() {
                "selection-text-color" => {
                    super::block_selection::set_text_color(block, 0, len, "red");
                    super::block_selection::toggle_text_format(
                        block,
                        0,
                        len,
                        super::block_selection::BlockFormat::Bold,
                    );
                }
                "selection-text-link" => {
                    super::block_selection::set_text_link(block, 0, len, "https://example.com");
                }
                "selection-react" => {
                    super::block_selection::toggle_block_reaction(
                        block,
                        0,
                        len,
                        "👍",
                        "Local user",
                    );
                }
                _ => {}
            }
        }
        let ai_config = AiProvider::Ollama.default_config();
        let ai_status = AiProbe::default();
        let ai_status_slot = Arc::new(Mutex::new(None));
        {
            let config = ai_config.clone();
            let slot = Arc::clone(&ai_status_slot);
            std::thread::spawn(move || {
                let status = AiProvider::Ollama.probe(&config);
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(status);
                }
            });
        }
        let onboarding_open = demo == "onboarding"
            || demo == "new-workspace"
            || (workspace.pages.is_empty() && !workspace.settings.onboarding_completed);
        let templates_open = demo == "templates";
        let mut crdt = CrdtSession::new();
        if let Some(page) = workspace.page(&demo_current_page) {
            crdt.open_page_with_workspace(page, &workspace);
        }
        let crdt_rx = client.subscribe_realtime();
        let awareness_session = super::crdt::new_session_id();
        let remote = RemoteState::for_client(&client);
        let catalog =
            catalog.unwrap_or_else(|| crate::model::WorkspaceCatalog::new(workspace.clone()));
        let mut catalog = catalog;
        if demo == "workspace-switcher" && catalog.workspaces.len() == 1 {
            let mut extra = Workspace::seed("Second workspace");
            extra.settings.id = "second-workspace".to_string();
            let active = workspace.settings.id.clone();
            catalog.add(extra);
            catalog.switch(&active);
        }
        let workspace_dialog = match demo.as_str() {
            "workspace-create" => Some(WorkspaceDialogMode::Create),
            "workspace-rename" => Some(WorkspaceDialogMode::Rename),
            _ => None,
        };
        let workspace_name = if demo == "workspace-create" {
            "My workspace".to_string()
        } else {
            workspace.name.clone()
        };
        let workspace_icon = workspace.settings.icon.clone();
        if demo == "asset-icon" {
            const DEMO_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" rx="14" fill="#4C8DFF"/><circle cx="32" cy="26" r="12" fill="white"/><rect x="14" y="42" width="36" height="8" rx="4" fill="white"/></svg>"##;
            if let Ok(image) =
                super::image_asset::validate_bytes(DEMO_SVG, super::image_asset::EMOJI_DIMENSION)
            {
                let name = super::image_asset::next_media_name(&workspace, None, image.mime, &[]);
                let asset = super::image_asset::asset_from_image(
                    name,
                    crate::model::ImageAssetKind::PageIcon,
                    image,
                )
                .with_page_id(Some("p-home"));
                let id = asset.id.clone();
                workspace.upsert_asset(asset);
                if let Some(page) = workspace.page_mut("p-home") {
                    page.icon = format!("asset:{id}");
                }
            }
        }
        let peek_page = if demo == "library-peek" || demo == "library-center" {
            workspace.pages.first().map(|page| page.id.clone())
        } else {
            None
        };
        let peek_mode = if demo == "library-center" {
            PeekMode::Center
        } else {
            PeekMode::default()
        };
        if demo_current_page != current_page {
            landing.pages = vec![demo_current_page.clone()];
            landing.active = 0;
        }
        let default_assistant = landing.surface == Some(super::DefaultDestination::Assistant)
            || demo == "assistant-chat";
        let (spelling, spelling_error) = device.dictionaries.load();
        let e2ee_store: Arc<dyn crate::credential_store::CredentialStore> =
            Arc::new(crate::credential_store::SystemCredentialStore::new());
        let mut app = Self {
            #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
            launcher: None,
            #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
            launcher_panel: None,
            session: SessionOwnership::Available(Box::new(DesktopSessionHandles {
                client,
                catalog: DesktopCatalog::with_writer(catalog, catalog_path, catalog_writer),
            })),
            recovery_baseline: matches!(storage_mode, DesktopStorageMode::Temporary { .. })
                .then(|| workspace.clone()),
            recovery_message: None,
            storage_mode,
            last_committed: workspace.clone(),
            pending_edits: PendingEdits::typing(),
            comments: std::cell::RefCell::new(crate::ui::comments::CommentCache::default()),
            sidebar_rows: std::cell::RefCell::new(super::sidebar_rows::SidebarCache::default()),
            workspace,
            current_page: demo_current_page.clone(),
            collaboration: CollaborationState {
                crdt,
                page: demo_current_page.clone(),
                receiver: crdt_rx,
                remote_awareness: Arc::new(Vec::new()),
                session: awareness_session,
                color: "#4C8BF5".to_string(),
                last_awareness: None,
            },
            remote,
            shutdown: Default::default(),
            pending_crdt: Vec::new(),
            pending_image_drops: Default::default(),
            image_viewer: None,
            video_viewer: None,
            video_job: None,
            server: ServerState {
                url: "http://127.0.0.1:8787".to_string(),
                active_url: None,
                email: "owner@workspace.local".to_string(),
                register: false,
                credentials: Default::default(),
                status: None,
                connected: false,
                busy: false,
                slot: Arc::new(Mutex::new(None)),
                account_operations: Default::default(),
            },
            tabs: landing.pages,
            active_tab: landing.active,
            remote_navigation_scope: None,
            restore_remote_tabs: false,
            closed_tabs: Vec::new(),
            sidebar_open: demo != "appbar-closed",
            expanded: Arc::new(HashSet::new()),
            search: SearchState {
                open: matches!(
                    demo.as_str(),
                    "search" | "filter-title" | "filter-created" | "filter-in" | "filter-hidden"
                ),
                query: if demo.starts_with("filter-") {
                    "o".to_string()
                } else {
                    String::new()
                },
                results: Arc::new(Vec::new()),
                title_only: demo == "filter-title",
                created_by: if demo == "filter-created" {
                    Some("Workspace Owner".to_string())
                } else {
                    None
                },
                in_page: if demo == "filter-in" {
                    Some("p-projects".to_string())
                } else {
                    None
                },
                has_comments: false,
                cache: SearchCache::default(),
                selected: 0,
            },
            notifications: Default::default(),
            account: Default::default(),
            settings: SettingsState {
                import_job: None,
                imported_batches: Default::default(),
                spelling: std::sync::Arc::new(spelling),
                spelling_error,
                dictionary_draft: None,
                people: Default::default(),
                device,
                open: matches!(
                    demo.as_str(),
                    "settings"
                        | "ai"
                        | "ai-error"
                        | "settings-12h"
                        | "settings-comma"
                        | "settings-general"
                        | "settings-people"
                        | "settings-offline"
                        | "settings-server"
                        | "settings-account"
                        | "settings-notifications"
                ),
                page: match demo.as_str() {
                    "ai" | "ai-error" => "AI assistant".to_string(),
                    "settings-general" => "General".to_string(),
                    "settings-people" => "People".to_string(),
                    "settings-offline" => "Offline".to_string(),
                    "settings-server" => "Server".to_string(),
                    "settings-account" => "Account".to_string(),
                    "settings-notifications" => "Notifications".to_string(),
                    _ => "Preferences".to_string(),
                },
                query: String::new(),
                status: None,
                dark,
                theme_dirty: false,
                database_display: Default::default(),
                zoom: 1.0,
                zoom_dirty: false,
            },
            onboarding_open,
            ai_chat: super::ai_chat::AiChat {
                open: default_assistant,
                focus_input: default_assistant,
                ..Default::default()
            },
            first_run_setup: false,
            sign_in_step: Default::default(),
            templates_open,
            library_open: landing.surface == Some(super::DefaultDestination::Library)
                || demo == "library"
                || demo == "library-peek"
                || demo == "library-center"
                || demo == "rename",
            library_tab: "Recents".to_string(),
            peek_page,
            child_page_draft: None,
            peek_mode,
            page_rename: if demo == "rename" {
                Some(("p-home".to_string(), "Home".to_string()))
            } else {
                None
            },
            library_shared,
            library_owner,
            sharing: SharingState {
                open: demo == "share",
                members: share_members,
                directory_status: Default::default(),
                general_access_page: None,
                invite_input: String::new(),
                invite_role: Role::Guest,
                invite_message: String::new(),
                invite_error: None,
                invite_status: None,
                general_access: share_general_access,
            },
            e2ee: E2eeState::default(),
            e2ee_store,
            workspace_create_e2ee: false,
            inbox_open: demo == "inbox",
            nav_history,
            nav_pos: 0,
            slash_for: slash_block,
            slash_actions: false,
            slash_pos: Pos2::new(560.0, 400.0),
            slash_query: if demo == "slash" {
                "head".to_string()
            } else {
                String::new()
            },
            slash_dismissed: None,
            sidebar_customize,
            sidebar_preset: None,
            sidebar_menu: match demo.as_str() {
                "customize-shortcut" => Some(SidebarMenu::Shortcut),
                "customize-section" => Some(SidebarMenu::Section),
                "customize-row-settings" => Some(SidebarMenu::RowSettings {
                    section: "favorites".to_string(),
                    shortcut: None,
                }),
                _ => None,
            },
            pending_reload: false,
            pending_duplicate_page: None,
            confirmation: crate::model::ConfirmationController::new(),
            editing_cycle: crate::model::EditingCycle::new(),
            conflict_compare: false,
            conflict_confirm_remote: false,
            #[cfg(debug_assertions)]
            gallery: None,
            screenshot,
            frames: 0,
            screenshot_requested: false,
            screenshot_done: Arc::new(AtomicBool::new(false)),
            new_tab_open: demo == "newtab",
            new_tab_query: String::new(),
            new_tab_selected: 0,
            ai: AiState {
                config: ai_config,
                provider: AiProvider::Ollama,
                other_configs: Default::default(),
                status: ai_status,
                checking: true,
                status_slot: ai_status_slot,
                answer: None,
                error: if demo == "ai-error" {
                    Some(
                        "Ollama is not available. Install the `ollama` CLI in PATH, or start the \
                         service and set OLLAMA_HOST to a reachable host:port."
                            .to_string(),
                    )
                } else {
                    None
                },
                progress: None,
                events: None,
            },
            shortcuts_open: demo == "shortcuts",
            fullscreen: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            undo_snapshot_at: f64::NEG_INFINITY,
            highlight_pane: true,
            filters: demo != "filter-hidden",
            icon_picker_open: matches!(
                demo.as_str(),
                "iconpicker"
                    | "iconpicker-icons"
                    | "iconpicker-search"
                    | "iconpicker-upload"
                    | "emoji-custom"
            ),
            icon_picker_tab: if demo == "iconpicker-icons" {
                IconTab::Icons
            } else if demo == "iconpicker-upload" {
                IconTab::Upload
            } else {
                IconTab::Emoji
            },
            icon_picker_query: if demo == "iconpicker-search" {
                "rocket".to_string()
            } else {
                String::new()
            },
            icon_category: if demo == "emoji-custom" {
                super::emoji_categories::EmojiCategory::Custom
            } else {
                super::emoji_categories::EmojiCategory::People
            },
            icon_recent: if demo == "iconpicker" {
                vec!["💡".to_string(), "🗓️".to_string()]
            } else {
                Vec::new()
            },
            custom_emoji_open: demo == "emoji-custom",
            custom_emoji_name: if demo == "emoji-custom" {
                "have-fun-with-it".to_string()
            } else {
                String::new()
            },
            custom_emoji_source: String::new(),
            custom_emoji_status: None,
            custom_emoji_pending: None,
            upload_source: String::new(),
            upload_status: None,
            discussion_page: if demo == "discussion" {
                Some("p-home".to_string())
            } else {
                None
            },
            editing_comment: None,
            open_comment_block: if demo == "block-comments" {
                Some("h1".to_string())
            } else {
                None
            },
            open_comment_focus: None,
            hovered_comment: None,
            page_comment_open: demo == "page-comment",
            page_actions_open: demo == "pageactions",
            page_status: None,
            saves: Default::default(),
            comment_input: String::new(),
            reply_to: None,
            inline_comment_block: None,
            inline_comment_input: String::new(),
            version_history_open: false,
            versions: Arc::new(Vec::new()),
            version_selected: 0,
            workspace_menu_open: demo == "workspace-switcher",
            app_menu_open: demo == "app-menu-file" || demo == "app-menu-view",
            compose_menu_open: demo == "compose-menu",
            desktop_session: DesktopSession::default(),
            workspace_dialog,
            workspace_name,
            workspace_icon,
            workspace_icon_asset: None,
            grid_menu_open: demo == "grid-menu",
            drag_from: None,
            drag_to: None,
            drag_before: false,
            focus_block: None,
            focus_block_at_end: false,
            page_selection,
            block_text_selection: None,
            block_toolbar_panel: if demo == "selection" || demo == "selection-text" {
                Some(BlockToolbarPanel::Type)
            } else if demo == "selection-text-color" {
                Some(BlockToolbarPanel::Color)
            } else if demo == "selection-text-link" {
                Some(BlockToolbarPanel::Link)
            } else if demo == "selection-comment" {
                Some(BlockToolbarPanel::Comment)
            } else if demo == "selection-react" {
                Some(BlockToolbarPanel::React)
            } else if demo == "selection-more" {
                Some(BlockToolbarPanel::More)
            } else {
                None
            },
            inline_link_input: String::new(),
            inline_selection: None,
            inline_comment_attachment: String::new(),
            inline_comment_status: None,
            comment_submissions: Default::default(),
            inline_comment_mention_open: false,
            demo_text_selection,
        };
        let member_id = app.current_member_id();
        app.e2ee
            .reset_for_workspace(&app.workspace, &member_id, app.e2ee_store.as_ref());
        app
    }
}

impl IonOfNotesApp {
    fn capture_requested_screenshot(&mut self, ctx: &egui::Context) {
        // --screenshot: draw ~120 frames, capture the window, save a PNG, exit.
        self.frames += 1;
        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            if !self.screenshot_requested && self.frames >= 110 {
                self.screenshot_requested = true;
                let done = Arc::clone(&self.screenshot_done);
                let target = path.clone();
                ctx.request_screenshot(move |image| {
                    let _ = screenshot::write_png(&target, &image);
                    done.store(true, Ordering::SeqCst);
                });
            }
            if (self.screenshot_done.load(Ordering::SeqCst) && self.frames >= 120)
                || self.frames >= 360
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for IonOfNotesApp {
    #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_launcher(ctx);
    }

    #[cfg(target_os = "android")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let scale = raw_input
            .viewports
            .get(&egui::ViewportId::ROOT)
            .and_then(|viewport| viewport.native_pixels_per_point)
            .unwrap_or_else(|| ctx.pixels_per_point());
        raw_input.safe_area_insets = Some(crate::android::safe_area_insets(scale));
        crate::android::install_ime_context(ctx);
        for event in crate::android::drain_ime_events() {
            match event {
                crate::android::ImeEvent::Preedit(text) => {
                    raw_input
                        .events
                        .push(egui::Event::Ime(egui::ImeEvent::Preedit {
                            text,
                            active_range_chars: None,
                        }));
                }
                crate::android::ImeEvent::Commit(text) => {
                    raw_input
                        .events
                        .push(egui::Event::Ime(egui::ImeEvent::Commit(text)));
                }
                crate::android::ImeEvent::Backspace => {
                    raw_input.events.push(egui::Event::Key {
                        key: egui::Key::Backspace,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
        }
    }

    fn ui(&mut self, root_ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        #[cfg(target_os = "android")]
        let mut inset_ui = {
            let root_rect = root_ui.max_rect();
            let safe_rect = root_ui.ctx().content_rect();
            let fill = root_ui.visuals().panel_fill;
            root_ui.painter().rect_filled(root_rect, 0.0, fill);
            let mut child = root_ui.new_child(egui::UiBuilder::new().max_rect(safe_rect));
            child.set_clip_rect(safe_rect);
            child
        };
        #[cfg(target_os = "android")]
        let ui = &mut inset_ui;
        #[cfg(not(target_os = "android"))]
        let ui = root_ui;
        let ctx = ui.ctx().clone();
        #[cfg(target_os = "android")]
        {
            crate::android::ensure_accessibility_bridge();
            let content = ctx.content_rect();
            let pixels_per_point = ctx.pixels_per_point();
            for request in crate::android::drain_accessibility_actions() {
                self.apply_accessibility_action(&request, content, pixels_per_point, &ctx);
            }
            crate::android::show_keyboard_if_requested(&ctx);
        }
        super::image_drop::sample_pointer(&ctx, frame);
        self.poll_video(&ctx);
        if self.screenshot.is_none()
            && !self.shutdown.has_workspace_operation()
            && self.storage_mode == DesktopStorageMode::Persistent
        {
            if let crate::app::DesktopApi::Local(server) = self.session.client().api()
                && let Some(revision) = self.saves.local.poll(server, &ctx)
            {
                self.confirm_catalog_revision(revision);
            }
            self.session.catalog_mut().poll_publication();
            if self.session.catalog().has_pending_publication() {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
            }
        }
        self.poll_encrypted_editor(&ctx);
        if self.handle_shutdown(ui) {
            super::render::resize_window_from_edges(&ctx);
            return;
        }
        #[cfg(debug_assertions)]
        if let Some(gallery) = &mut self.gallery {
            if gallery.render(ui, &ctx) {
                self.request_close(&ctx);
            }
            super::render::resize_window_from_edges(&ctx);
            self.capture_requested_screenshot(&ctx);
            return;
        }
        super::autoscroll::begin(&ctx);
        super::image_asset::publish(&ctx, &self.workspace.assets);
        if let Some(block_id) = self.demo_text_selection.clone()
            && let Some(page) = self.workspace.page(&self.current_page)
            && let Some((index, block)) = page
                .blocks
                .iter()
                .enumerate()
                .find(|(_, block)| block.id == block_id)
        {
            let edit_id = egui::Id::unique(("block_edit", &block.id, index));
            let mut state = egui::TextEdit::load_state(&ctx, edit_id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(block.text.chars().count()),
                )));
            egui::TextEdit::store_state(&ctx, edit_id, state);
            ctx.memory_mut(|memory| memory.request_focus(edit_id));
        }
        let dark = self.settings.device.theme.is_dark(&ctx);
        if self.settings.theme_dirty || dark != self.settings.dark {
            self.settings.dark = dark;
            apply_theme(&ctx, dark, self.settings.device.high_contrast);
            self.settings.theme_dirty = false;
        }
        if self.settings.zoom_dirty {
            ctx.set_zoom_factor(self.settings.zoom);
            self.settings.zoom_dirty = false;
        }
        self.poll_ai();
        if self.ai.checking || self.ai.events.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.poll_server();
        if self.server.busy || self.server.account_operations.is_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.poll_account(&ctx);
        self.poll_import(&ctx);
        self.poll_cover(&ctx);
        let now = ctx.input(|i| i.time);
        self.poll_remote(now);
        if self.session.available().is_some() {
            self.poll_encryption();
        }
        if self.workspace_is_encrypted()
            && self.session.available().is_some()
            && (self.e2ee.unlocked()
                || self.e2ee.shared_access
                || self.sharing.open
                || (self.settings.open && self.settings.page == "Encryption"))
        {
            if now >= self.e2ee.next_refresh {
                self.e2ee.next_refresh = now + 2.;
                self.refresh_e2ee_devices();
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(2));
        } else {
            self.e2ee.next_refresh = 0.;
        }
        self.sync_crdt();
        if self.remote.is_remote() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        if !self.icon_picker_open
            && ctx.input(|input| input.events.is_empty() && !input.pointer.any_down())
        {
            super::page_icon::warm_emoji_background(&ctx);
        }
        // Reset the per-frame "pointer is over a block" flag used by the
        // release-based drag drop (spec-060).
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::unique("block_drag_over"), false);
        });

        let popup_open = self.new_tab_open
            || self.search.open
            || self.icon_picker_open
            || self.page_actions_open
            || self.version_history_open
            || self.shortcuts_open
            || self.first_run_setup
            || self.slash_for.is_some();
        let block_editor_focused = ctx.data(|data| {
            data.get_temp::<bool>(egui::Id::unique("block_editor_focused"))
                .unwrap_or(false)
        });
        let switcher_open = self.new_tab_open;
        let (actions, consumed) =
            collect_shortcuts(&ctx, switcher_open, self.search.open, block_editor_focused);
        if !consumed.is_empty() {
            ctx.input_mut(|i| {
                i.events.retain(|event| match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => !consumed.iter().any(|(k, m)| k == key && m == modifiers),
                    _ => true,
                });
            });
        }
        let welcome_modal = self.first_run_setup && !self.settings.open;
        let mut commands: Vec<Command> = actions
            .iter()
            .filter(|action| !welcome_modal || **action == crate::shortcuts::Action::Exit)
            .filter(|action| {
                (self.image_viewer.is_none() && self.video_viewer.is_none())
                    || matches!(
                        action,
                        crate::shortcuts::Action::Exit | crate::shortcuts::Action::CloseOverlay
                    )
            })
            .map(|a| self.command_for_action(*a))
            .collect();
        self.poll_image_drops(&mut commands);
        self.collect_workspace_conflict_shortcuts(&ctx, &mut commands);

        if !self.settings.open && !ctx.memory(|memory| memory.top_modal_layer().is_some()) {
            ctx.input(|input| {
                if input.pointer.button_clicked(egui::PointerButton::Extra1) {
                    commands.push(Command::GoBack);
                }
                if input.pointer.button_clicked(egui::PointerButton::Extra2) {
                    commands.push(Command::GoForward);
                }
            });
        }

        // Snapshot before rendering only when this frame can mutate the
        // workspace. Idle frames and popup-only frames (emoji picker, menus)
        // must not deep-clone the workspace just to discover that nothing
        // changed (spec-101).
        let overlay_open = popup_open
            || self.ai_chat.open
            || self.settings.open
            || self.sharing.open
            || self.inbox_open
            || self.onboarding_open
            || self.templates_open;
        let text_input_active = ctx.memory(|memory| memory.focused().is_some())
            && ctx.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Text(_) | egui::Event::Key { pressed: true, .. }
                    )
                })
            });
        let may_mutate = frame_may_mutate(
            commands.is_empty(),
            ctx.input(|i| i.pointer.any_click() || i.pointer.any_down()),
            text_input_active,
            overlay_open,
        );
        // Group a burst of typing into one undo entry and avoid cloning the
        // workspace on every keystroke (spec-141, spec-146). Pure text edits
        // capture only the current page; clicks, overlays and keyboard
        // commands still take a full snapshot.
        let now = ctx.input(|i| i.time);
        let full_capture = !commands.is_empty()
            || ctx.input(|i| i.pointer.any_click() || i.pointer.any_down())
            || overlay_open;
        let mut frame_before = if may_mutate && now - self.undo_snapshot_at > 0.8 {
            self.undo_snapshot_at = now;
            if full_capture {
                Some(super::undo::UndoCapture::Snapshot(Box::new(
                    self.workspace.clone(),
                )))
            } else if let Some(block_id) =
                ctx.data(|data| data.get_temp::<String>(egui::Id::unique("block_text_focus")))
            {
                Some(super::undo::UndoCapture::Block {
                    page_id: self.current_page.clone(),
                    block: self.workspace.block(&block_id).cloned().map(Box::new),
                    block_id,
                })
            } else {
                let page_id = self.current_page.clone();
                Some(super::undo::UndoCapture::Page {
                    page: self.workspace.page(&page_id).cloned().map(Box::new),
                    page_id,
                })
            }
        } else {
            None
        };

        self.refresh_search(&ctx, now);

        let palette = Palette::for_theme(self.settings.dark)
            .with_high_contrast(self.settings.device.high_contrast);
        self.ensure_personal_sidebar();
        let view = self.view_state();
        let sidebar_t = ctx.animate_bool_with_time(
            egui::Id::unique("sidebar_open_anim"),
            self.sidebar_open,
            super::constants::PANE_SLIDE.as_secs_f32(),
        );
        let sidebar_width = SIDEBAR_WIDTH * sidebar_t;
        let app_bar_left = super::render::app_bar_left_width(SIDEBAR_WIDTH, sidebar_t);

        // Reserve the custom window chrome. The renderer assigns pointer
        // ownership after it lays out the controls and draggable space.
        let title_bar = egui::Panel::top("title_bar")
            .exact_size(TITLE_BAR_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(palette.chrome))
            .show(ui, |ui| ui.available_rect_before_wrap())
            .inner;

        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::unique("block_editor_focused"), false);
        });
        if sidebar_width >= 1.0 {
            egui::Panel::left("sidebar")
                .exact_size(sidebar_width)
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(palette.sidebar))
                .show(ui, |ui| {
                    let visible = ui.available_rect_before_wrap();
                    let mut pane = visible;
                    pane.min.x = visible.right() - SIDEBAR_WIDTH;
                    let mut builder = egui::UiBuilder::new()
                        .id_salt("sidebar_contents")
                        .max_rect(pane);
                    if !view.sidebar_open {
                        builder = builder.disabled();
                    }
                    let mut pane_ui = ui.new_child(builder);
                    pane_ui.set_clip_rect(ui.clip_rect().intersect(visible));
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(&mut pane_ui, |ui| {
                            let sidebar_view = super::render::SidebarView::from(&view);
                            render_sidebar(
                                ui,
                                &self.workspace,
                                &sidebar_view,
                                &palette,
                                &mut commands,
                            );
                        });
                });
        }

        // Reserve the title bar first, but register its controls after the sidebar.
        let mut title_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("title_controls")
                .max_rect(title_bar),
        );
        title_ui.set_clip_rect(title_bar);
        let chrome_view = crate::ui::view::ChromeView::from(&view);
        render_title_bar(
            &mut title_ui,
            &self.workspace,
            &chrome_view,
            &palette,
            &mut commands,
            app_bar_left,
        );

        let encrypted = self.workspace_is_encrypted();
        let unlocked = self.e2ee.unlocked();
        let shared_access = self.e2ee.shared_access;
        let verified = self.encrypted_pages_verified();
        if encrypted {
            self.refresh_encrypted_pages(now, false);
        }
        let mut encrypted_intent = super::e2ee::editor::Intent::None;
        let mut recovery_action = None;
        let content_view = super::render::ContentView::from(&view);
        let workspace_mut = &mut self.workspace;
        if let Some(page_id) = view.discussion_page.clone() {
            egui::Panel::right("discussion_peek")
                .resizable(false)
                .exact_size(super::constants::DISCUSSION_PANEL_WIDTH)
                .frame(egui::Frame::NONE.fill(palette.content).inner_margin(
                    egui::Margin::symmetric(
                        super::constants::SPACE_24 as i8,
                        super::constants::SPACE_16 as i8,
                    ),
                ))
                .show(ui, |ui| {
                    super::render::render_discussion(
                        ui,
                        workspace_mut,
                        &page_id,
                        &content_view,
                        &palette,
                        &mut commands,
                    );
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.content))
            .show(ui, |ui| {
                recovery_action = super::temporary_workspace::render_banner(
                    ui,
                    &palette,
                    &self.storage_mode,
                    self.recovery_message.as_deref(),
                );
                if encrypted {
                    encrypted_intent = self.e2ee.editor.render(
                        ui,
                        unlocked,
                        shared_access,
                        verified,
                        &mut commands,
                    );
                } else {
                    if self.confirmation.has_conflicts() {
                        super::conflict_view::render_workspace_conflicts(
                            ui,
                            self.confirmation.conflicts(),
                            self.confirmation.conflict_context(),
                            workspace_mut,
                            self.conflict_compare,
                            self.conflict_confirm_remote,
                            &palette,
                            &mut commands,
                        );
                    }
                    render_content(ui, workspace_mut, &content_view, &palette, &mut commands);
                }
            });

        if encrypted {
            self.apply_encrypted_editor_intent(encrypted_intent, &ctx);
        }

        // A block drag ends on pointer release anywhere, not only over the
        // six-dot handle. Releasing outside a block cancels the move.
        if self.drag_from.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
            let over = ctx
                .data(|data| data.get_temp::<bool>(egui::Id::unique("block_drag_over")))
                .unwrap_or(false);
            let in_editor = ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| p.x > sidebar_width && p.y > TITLE_BAR_HEIGHT + 40.0);
            commands.push(if over || in_editor {
                Command::DropBlock
            } else {
                Command::CancelBlockDrag
            });
        }

        #[cfg(all(feature = "desktop", any(windows, target_os = "linux")))]
        let floating = self.render_launcher(&ctx, &view, &palette, &mut commands);
        #[cfg(not(all(feature = "desktop", any(windows, target_os = "linux"))))]
        let floating = false;
        if view.search.open && !floating {
            render_search(&ctx, &self.workspace, &view, &palette, &mut commands);
        }
        if view.settings.open {
            render_settings(
                &ctx,
                &mut self.workspace,
                &view,
                &mut self.server.credentials,
                &super::view::AiView::from(&self.ai),
                &palette,
                &mut commands,
            );
        }
        if self.ai_chat.open && !floating {
            let mode = self.ai_approval_mode();
            super::ai_chat::render_assistant(
                &ctx,
                &mut self.ai_chat,
                &super::ai_chat::AssistantStatus::from(&self.ai),
                mode,
                self.settings.device.enter_new_line,
                &palette,
                &mut commands,
            );
        }
        if view.onboarding_open {
            render_onboarding(&ctx, &view, &palette, &mut commands);
        }
        if self.first_run_setup && !self.settings.open {
            let step = self.sign_in_step;
            super::dialogs::render_first_run_setup(
                &ctx,
                &view.server,
                &mut self.server.credentials,
                step,
                &palette,
                &mut commands,
            );
        }
        if view.templates_open {
            render_templates(&ctx, &view, &palette, &mut commands);
        }
        if view.sharing.open {
            render_share(&ctx, &view, &palette, &mut commands);
        }
        if view.inbox_open {
            render_inbox(&ctx, &view, &palette, &mut commands);
        }
        if view.new_tab_open {
            render_new_tab(&ctx, &self.workspace, &view, &palette, &mut commands);
        }
        if view.shortcuts_open {
            render_shortcuts(&ctx, &view, &palette, &mut commands);
        }
        if let Some(block) = view.slash_for.as_ref() {
            if view.slash_actions {
                if let Some(target) = self.workspace.block(block) {
                    super::dialogs::block_actions::render(
                        &ctx,
                        target,
                        view.slash_pos,
                        &palette,
                        &mut commands,
                    );
                } else {
                    commands.push(Command::CloseSlash);
                }
            } else {
                render_slash(&ctx, block, &view, &palette, &mut commands);
            }
        }
        if view.icon_picker_open {
            render_icon_picker(&ctx, &view, &self.workspace.assets, &palette, &mut commands);
        }
        if view.page_actions_open {
            render_page_actions(&ctx, &self.workspace, &view, &palette, &mut commands);
        }
        if view.version_history_open {
            render_version_history(&ctx, &view, &palette, &mut commands);
        }
        if view.app_menu_open {
            render_app_menu(&ctx, &palette, &mut commands);
        }
        if view.compose_menu_open {
            render_compose_menu(&ctx, &palette, &mut commands);
        }
        if view.workspace_dialog.is_some() {
            render_workspace_dialog(&ctx, &view, &palette, &mut commands);
        }
        if view.workspace_menu_open {
            render_workspace_menu(&ctx, &self.workspace, &view, &palette, &mut commands);
        }
        if let Some(ref menu) = view.sidebar_menu {
            render_sidebar_menu(&ctx, menu, &self.workspace, &view, &palette, &mut commands);
        }
        if view.grid_menu_open {
            render_grid_menu(&ctx, &palette, &mut commands);
        }
        self.collect_editor_notifications(&ctx);
        self.notifications.render(
            &ctx,
            &self.workspace,
            &self.settings.device,
            &palette,
            &mut commands,
        );

        self.render_image_viewer(&ctx, &palette, &mut commands);
        self.render_video_viewer(&ctx, &palette, &mut commands);
        super::link_preview::render(
            &ctx,
            &self.workspace,
            &palette,
            !overlay_open
                && self.image_viewer.is_none()
                && self.video_viewer.is_none()
                && !self.first_run_setup,
        );
        if !overlay_open
            && !self.first_run_setup
            && !self.library_open
            && self.image_viewer.is_none()
            && self.video_viewer.is_none()
            && self.workspace_dialog.is_none()
            && !super::image_drop::take_dropped_images(&ctx).is_empty()
        {
            self.page_status = Some(crate::i18n::t("image_drop_editor_required"));
        }
        if frame_before.is_none() && commands.iter().any(Command::forces_undo_snapshot) {
            self.undo_snapshot_at = now;
            frame_before = Some(super::undo::UndoCapture::Snapshot(Box::new(
                self.workspace.clone(),
            )));
        }
        super::autoscroll::finish(&ctx);
        let editor_interaction = text_input_active
            || ctx.input(|input| input.pointer.any_down() || input.pointer.any_click());
        self.apply_commands(commands, &ctx, frame_before, editor_interaction);
        if self.video_busy() {
            ctx.request_repaint();
        }
        self.render_save_feedback(&ctx, &palette);
        if let Some(action) = recovery_action {
            self.apply_recovery_action(action);
        }
        super::render::resize_window_from_edges(&ctx);

        #[cfg(target_os = "android")]
        if !ctx.egui_wants_keyboard_input() {
            crate::android::clear_keyboard_opened();
        }
        #[cfg(target_os = "android")]
        if ctx.input(|input| input.pointer.any_click()) {
            // Android can hide the soft keyboard without clearing egui focus;
            // tapping an editor must reopen the IME. Defer to the next frame so
            // egui has updated focus and egui-winit has applied this frame's
            // IME visibility.
            crate::android::request_keyboard();
            ctx.request_repaint();
        }
        #[cfg(target_os = "android")]
        crate::android::update_accessibility_tree(self, &ctx);
        self.capture_requested_screenshot(&ctx);
    }

    fn on_exit(&mut self) {
        #[cfg(debug_assertions)]
        if self.gallery.is_some() {
            return;
        }
        self.remember_navigation();
    }
}

impl IonOfNotesApp {
    pub(super) fn navigation_key(&self) -> Option<String> {
        match &self.storage_mode {
            DesktopStorageMode::Persistent => Some(self.workspace.settings.id.clone()),
            DesktopStorageMode::Remote => self
                .remote_navigation_scope
                .as_ref()
                .map(|scope| format!("{scope}:{}", self.workspace.settings.id)),
            DesktopStorageMode::Temporary { .. } => None,
        }
    }

    pub(super) fn remember_navigation(&mut self) {
        if self.screenshot.is_none()
            && self.settings.device.remember_last_page
            && let Some(key) = self.navigation_key()
        {
            self.settings.device.saved_tabs.insert(
                key,
                super::SavedTabs {
                    pages: self.tabs.clone(),
                    active: self.active_tab,
                },
            );
            if let Err(error) = self.settings.device.save() {
                tracing::warn!(%error, "could not remember the desktop tabs");
            }
        }
    }
}
