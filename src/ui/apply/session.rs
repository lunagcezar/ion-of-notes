//! State shared by workspace and client transitions.

use crate::app::DesktopApi;
use crate::client::Client;
use crate::collab::{Access, Role};
use crate::model::Workspace;
use std::sync::Arc;
use uuid::Uuid;

use super::super::app::{NotionApp, RemoteState, SharingState};
use super::super::crdt::CrdtSession;
use super::super::edit_queue::PendingEdits;

impl NotionApp {
    pub(super) fn replace_client(&mut self, mut client: Client<DesktopApi>, workspace: Workspace) {
        let keep_server_settings = self.settings.open && self.settings.page == "Server";
        if let DesktopApi::Local(server) = client.api_mut() {
            server.enable_async_persistence();
        }
        self.remote = RemoteState::for_client(&client);
        self.client = client;
        self.show_workspace(workspace);
        self.settings.open = keep_server_settings;
    }

    pub(super) fn show_workspace(&mut self, workspace: Workspace) {
        self.close_overlays();
        self.workspace = workspace;
        self.last_committed = self.workspace.clone();
        self.reset_session_editor();
        self.reset_session_account();
        self.reset_session_collaboration();
        self.refresh_sidebar_shares();
    }

    fn reset_session_editor(&mut self) {
        self.comments.borrow_mut().invalidate();
        *self.sidebar_rows.borrow_mut() = Default::default();
        self.current_page = self.settings.device.default_page(&self.workspace, None);
        self.tabs = if self.current_page.is_empty() {
            Vec::new()
        } else {
            vec![self.current_page.clone()]
        };
        self.active_tab = 0;
        self.closed_tabs.clear();
        self.nav_history.clone_from(&self.tabs);
        self.nav_pos = 0;
        self.pending_edits = PendingEdits::new(0.25);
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
    }

    fn reset_session_account(&mut self) {
        self.settings.query.clear();
        self.settings.status = None;
        self.settings.account = Default::default();
        self.settings.people = Default::default();
        self.settings.import_job = None;
        self.settings.imported_batches.clear();
        self.notifications = Default::default();
        self.ai.query.clear();
        self.ai.clear_result();
        self.server.password.clear();
        self.server.invite_token.clear();
        self.server.current_password.clear();
        self.server.new_password.clear();
        self.server.confirm_password.clear();
        self.server.reset_email.clear();
        self.server.reset_password.clear();
        self.server.register = false;
        self.server.slot = Default::default();
        self.server.busy = false;
    }

    fn reset_session_collaboration(&mut self) {
        self.sharing = SharingState {
            open: false,
            members: Default::default(),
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
        self.collaboration.crdt = CrdtSession::new();
        self.collaboration.page.clear();
        self.collaboration.receiver = self.client.subscribe_realtime();
        self.collaboration.remote_awareness = Arc::new(Vec::new());
        self.collaboration.session = Uuid::new_v4().to_string();
        self.collaboration.last_awareness = None;
    }
}
