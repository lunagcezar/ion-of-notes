//! State shared by workspace and client transitions.

use crate::app::{
    DesktopApi,
    desktop_session::{
        DesktopCatalog, DesktopSession, DesktopSessionHandles, DesktopStorageMode, LocalSession,
        SessionOwnership,
    },
};
use crate::client::Client;
use crate::collab::{Access, Role};
use crate::model::Workspace;
use std::sync::Arc;

use super::super::app::{IonOfNotesApp, RemoteState, SharingState};
use super::super::crdt::CrdtSession;
use super::super::edit_queue::PendingEdits;

impl IonOfNotesApp {
    pub(in crate::ui) fn install_local_session(&mut self, local: LocalSession) {
        let storage_mode = local.storage_mode();
        let catalog = DesktopCatalog::new(local.catalog, local.catalog_path);
        self.install_session(local.client, catalog, local.workspace, storage_mode);
        self.server.connected = false;
    }

    fn install_session(
        &mut self,
        mut client: Client<DesktopApi>,
        catalog: DesktopCatalog,
        workspace: Workspace,
        storage_mode: DesktopStorageMode,
    ) {
        self.remember_navigation();
        self.remote_navigation_scope = None;
        if storage_mode == DesktopStorageMode::Persistent {
            DesktopSession::prepare(&mut client);
        }
        self.session =
            SessionOwnership::Available(Box::new(DesktopSessionHandles { client, catalog }));
        self.activate_session(workspace, storage_mode, false);
    }

    pub(super) fn replace_client(
        &mut self,
        mut client: Client<DesktopApi>,
        workspace: Workspace,
        storage_mode: DesktopStorageMode,
        navigation_scope: Option<String>,
        restore: bool,
    ) {
        self.remember_navigation();
        self.remote_navigation_scope = navigation_scope;
        if storage_mode == DesktopStorageMode::Persistent {
            DesktopSession::prepare(&mut client);
        }
        match &mut self.session {
            SessionOwnership::Available(handles) => handles.client = client,
            SessionOwnership::InOperation | SessionOwnership::Recovery => {
                let catalog = DesktopCatalog::new(
                    crate::model::WorkspaceCatalog::new(workspace.clone()),
                    None,
                );
                self.session = SessionOwnership::Available(Box::new(DesktopSessionHandles {
                    client,
                    catalog,
                }));
            }
        }
        self.activate_session(workspace, storage_mode, restore);
    }

    fn activate_session(
        &mut self,
        workspace: Workspace,
        storage_mode: DesktopStorageMode,
        restore: bool,
    ) {
        let keep_server_settings = self.settings.open && self.settings.page == "Server";
        self.recovery_baseline =
            matches!(storage_mode, DesktopStorageMode::Temporary { .. }).then(|| workspace.clone());
        if self.recovery_baseline.is_some() {
            self.editing_cycle.require_recovery();
        }
        self.recovery_message = None;
        self.storage_mode = storage_mode;
        self.remote = RemoteState::for_client(self.session.client());
        self.show_workspace(workspace, restore);
        if keep_server_settings {
            self.settings.open = true;
            self.settings.page = "Server".to_string();
        }
    }

    pub(in crate::ui) fn show_workspace(&mut self, mut workspace: Workspace, restore: bool) {
        self.close_overlays();
        workspace.ensure_inline_databases();
        self.workspace = workspace;
        self.last_committed = self.workspace.clone();
        self.saves = Default::default();
        self.reset_session_editor(restore);
        self.reset_session_account();
        self.reset_session_collaboration();
        let member_id = self.current_member_id();
        self.e2ee
            .reset_for_workspace(&self.workspace, &member_id, self.e2ee_store.as_ref());
        self.refresh_e2ee_devices();
        self.refresh_sidebar_shares();
        let scope = self.comment_submission_scope();
        self.comment_submissions.switch_scope(&scope);
    }

    fn reset_session_editor(&mut self, restore: bool) {
        self.comments.borrow_mut().invalidate();
        *self.sidebar_rows.borrow_mut() = Default::default();
        let landing = self.settings.device.landing(
            &self.workspace,
            None,
            restore,
            self.navigation_key().as_deref(),
        );
        self.current_page = landing
            .pages
            .get(landing.active)
            .cloned()
            .unwrap_or_default();
        self.tabs = landing.pages;
        self.active_tab = landing.active;
        self.closed_tabs.clear();
        self.nav_history = self
            .tabs
            .get(self.active_tab)
            .cloned()
            .into_iter()
            .collect();
        self.nav_pos = 0;
        self.pending_edits = PendingEdits::typing();
        self.editing_cycle.switch_session(false);
        self.pending_reload = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.undo_snapshot_at = f64::NEG_INFINITY;
        self.search = Default::default();
        self.library_open = false;
        self.library_tab = "Recents".to_owned();
        self.expanded = Default::default();
        self.page_rename = None;
        self.workspace_menu_open = false;
        self.workspace_dialog = None;
        self.workspace_icon_asset = None;
        self.app_menu_open = false;
        self.grid_menu_open = false;
        self.sidebar_customize = false;
        self.new_tab_query.clear();
        self.new_tab_selected = 0;
        self.slash_query.clear();
        self.slash_dismissed = None;
        self.focus_block = None;
        self.custom_emoji_open = false;
        self.custom_emoji_name.clear();
        self.custom_emoji_source.clear();
        self.custom_emoji_pending = None;
        self.custom_emoji_status = None;
        self.upload_source.clear();
        self.upload_status = None;
        self.page_status = None;
        self.versions = Default::default();
        self.version_selected = 0;
        self.open_default_surface(landing.surface);
    }

    fn reset_session_account(&mut self) {
        self.settings.query.clear();
        self.settings.status = None;
        self.account = Default::default();
        self.settings.people = Default::default();
        self.settings.import_job = None;
        self.settings.imported_batches.clear();
        self.notifications = Default::default();
        self.ai.clear_result();
        self.ai_chat = super::super::ai_chat::AiChat {
            open: self.ai_chat.open,
            focus_input: self.ai_chat.open,
            ..Default::default()
        };
        self.server.credentials = Default::default();
        self.server.register = false;
        self.invalidate_connection_request();
    }

    fn reset_session_collaboration(&mut self) {
        self.sharing = SharingState {
            open: false,
            members: Default::default(),
            directory_status: Default::default(),
            general_access_page: None,
            invite_input: String::new(),
            invite_role: Role::Guest,
            invite_message: String::new(),
            invite_error: None,
            invite_status: None,
            general_access: Access::None,
        };
        self.library_shared = Default::default();
        self.library_owner.clear();
        self.comment_input.clear();
        self.inline_comment_input.clear();
        self.inline_comment_block = None;
        self.inline_comment_mention_open = false;
        self.inline_comment_attachment.clear();
        self.inline_comment_status = None;
        self.inline_link_input.clear();
        self.pending_crdt.clear();
        self.video_job = None;
        self.video_viewer = None;
        self.collaboration.crdt = CrdtSession::new();
        self.collaboration.page.clear();
        self.collaboration.receiver = self.session.client().subscribe_realtime();
        self.collaboration.remote_awareness = Arc::new(Vec::new());
        self.collaboration.session = crate::ui::crdt::new_session_id();
        self.collaboration.last_awareness = None;
    }
}
