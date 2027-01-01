//! Command application and app-state transitions.
//!
//! `IonOfNotesApp` owns the state; this module applies the collected `Command`s
//! through the client and keeps navigation, tabs, history and panels coherent.
//! Splitting it from the struct/eframe shell keeps `ui::app` small (SRP,
//! spec-017).

use crate::collab::{Role, general_access};
use crate::model::{Block, Page};
use crate::server::realtime::{Awareness, ServerMessage};
use crate::shortcuts::Action;
use crate::templates;
use crate::ui::commands::{AiCommand, SearchCommand};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use std::sync::Arc;
use uuid::Uuid;

use super::app::IonOfNotesApp;
use super::commands::{Command, CommandFamily, PeekMode, SidebarCmd};

mod account;
mod ai;
mod blocks;
mod comments;
mod crdt;
mod e2ee;
mod library;
mod navigation;
mod page_actions;
mod remote;
mod search;
mod server;
mod session;
mod settings;
mod sharing;
mod tabs;
mod workspace;
use super::edit_queue::{CommitPlan, execute_plan_report, plan_for};
use super::view::{SearchView, ServerView, SettingsView, SharingView, ViewState};

pub(super) fn set_block_text(blocks: &mut [Block], block_id: &str, text: &str) -> bool {
    for block in blocks {
        if block.id == block_id {
            block.text = text.to_string();
            block.normalize();
            return true;
        }
        if set_block_text(&mut block.children, block_id, text) {
            return true;
        }
    }
    false
}

impl IonOfNotesApp {
    /// The authenticated member id used for local reaction ownership and
    /// author display. It is an identity, never a display name (spec-182).
    pub(super) fn current_member_id(&self) -> String {
        if let Some(profile) = &self.account.view.profile {
            return profile.user_id.clone();
        }
        if let Some(member) = &self.e2ee.shared_member {
            return member.clone();
        }
        let email = self.server.email.trim();
        if !email.is_empty()
            && let Some(member) = self
                .sharing
                .members
                .iter()
                .find(|member| member.email.eq_ignore_ascii_case(email))
        {
            return member.id.clone();
        }
        self.sharing
            .members
            .iter()
            .find(|member| member.role == crate::collab::Role::Owner)
            .map(|member| member.id.clone())
            .unwrap_or_else(|| "m-owner".to_string())
    }

    pub(super) fn view_state(&self) -> ViewState {
        let _span = tracing::trace_span!("ui.view_state").entered();
        let current_member_id = self.current_member_id();
        let comments =
            self.comments
                .borrow_mut()
                .get(&self.workspace, &self.current_page, &current_member_id);
        let tree_rows = self
            .sidebar_rows
            .borrow_mut()
            .get(&self.workspace, &self.expanded);
        let (available_offline, lock_page) = self
            .workspace
            .page(&self.current_page)
            .map(|p| (p.available_offline, !p.editable()))
            .unwrap_or((false, false));
        let page_icon = self
            .workspace
            .page(&self.current_page)
            .map(|p| p.icon.clone())
            .unwrap_or_default();
        ViewState {
            current_page: self.current_page.clone(),
            image_move_pages: self
                .workspace
                .pages
                .iter()
                .filter(|page| self.can_move_image_between_pages() && page.editable())
                .map(|page| (page.id.clone(), page.title.clone()))
                .collect(),
            image_drop_slots: self
                .pending_image_drops
                .iter()
                .map(|job| job.target.clone())
                .collect(),
            comments,
            tree_rows,
            page_icon,
            remote_cursors: Arc::clone(&self.collaboration.remote_awareness),
            server: ServerView {
                url: self.server.url.clone(),
                active_url: self.server.active_url.clone(),
                endpoint_count: crate::app::parse_server_endpoints(&self.server.url)
                    .map(|endpoints| endpoints.len())
                    .unwrap_or(1),
                email: self.server.email.clone(),
                register: self.server.register,
                status: self
                    .server
                    .status
                    .as_ref()
                    .map(super::server_status::ServerStatus::label),
                connected: self.server.connected,
                busy: self.server.account_operations.blocks(self.server.busy),
                account_operation: self.server.account_operations.view(self.server.busy),
            },
            tabs: self.tabs.clone(),
            active_tab: self.active_tab,
            sidebar_open: self.sidebar_open,
            search: SearchView {
                open: self.search.open,
                query: self.search.query.clone(),
                results: self.current_search_results().cloned().unwrap_or_default(),
                title_only: self.search.title_only,
                created_by: self.search.created_by.clone(),
                in_page: self.search.in_page.clone(),
                has_comments: self.search.has_comments,
                selected: self.search.selected,
            },
            settings: SettingsView {
                importing: self.settings.import_job.is_some(),
                imported_batches: self
                    .settings
                    .imported_batches
                    .get(&self.workspace.settings.id)
                    .cloned()
                    .unwrap_or_default(),
                spelling: self.settings.spelling.clone(),
                spelling_error: self.settings.spelling_error.clone(),
                dictionary_draft: self.settings.dictionary_draft.clone(),
                account: self.account.view.clone(),
                people: self.settings.people.clone(),
                roster_role: self.roster_role(),
                device: self.settings.device.clone(),
                open: self.settings.open,
                page: self.settings.page.clone(),
                query: self.settings.query.clone(),
                status: self.settings.status.clone(),
                number_format: self
                    .settings
                    .device
                    .number_format
                    .unwrap_or(self.workspace.settings.number_format),
                time_format: self
                    .settings
                    .device
                    .time_format
                    .unwrap_or(self.workspace.settings.time_format),
                appearance: self
                    .workspace
                    .page(&self.current_page)
                    .map_or_default(|page| page.appearance),
                database_display: self.settings.database_display,
            },
            onboarding_open: self.onboarding_open,
            templates_open: self.templates_open,
            custom_templates: self.workspace.settings.custom_templates.clone(),
            library_open: self.library_open,
            library_tab: self.library_tab.clone(),
            peek_page: self.peek_page.clone(),
            child_page_draft: self.child_page_draft.clone(),
            peek_mode: self.peek_mode,
            page_rename: self.page_rename.clone(),
            library_shared: Arc::clone(&self.library_shared),
            library_owner: self.library_owner.clone(),
            sharing: SharingView {
                open: self.sharing.open,
                members: Arc::clone(&self.sharing.members),
                directory_status: self.sharing.directory_status.clone(),
                invite_input: self.sharing.invite_input.clone(),
                invite_error: self.sharing.invite_error.clone(),
                invite_status: self.sharing.invite_status.clone(),
                general_access: self.sharing.general_access,
                e2ee_mode: self.workspace.settings.content_mode
                    == crate::model::WorkspaceContentMode::E2ee,
                e2ee_unlocked: self.e2ee.unlocked(),
                e2ee_device_count: {
                    let member = self.current_member_id();
                    self.e2ee
                        .devices
                        .iter()
                        .filter(|d| {
                            d.is_trusted()
                                && d.member_id == member
                                && d.workspace_id == self.workspace.settings.id
                        })
                        .count()
                },
            },
            e2ee: super::view::E2eeView {
                mode: self.workspace.settings.content_mode,
                unlocked: self.e2ee.unlocked(),
                recovery_key: self.e2ee.recovery_key.clone(),
                device_id: self.e2ee.device_id.clone(),
                device_public_key: self.e2ee.device_public_key.clone(),
                unlock_input: self.e2ee.unlock_input.clone(),
                pairing_request: self.e2ee.pairing_request.clone(),
                pending_setup: self.e2ee.pending_setup,
                recovery_unlock: self.e2ee.recovery_unlock,
                status: self.e2ee.status.clone(),
                error: self.e2ee.error.clone(),
                devices: Arc::clone(&self.e2ee.devices),
                device_trusted: self.e2ee.device_trusted,
                member_id: current_member_id.clone(),
                revoke_target: self.e2ee.revoke_target.clone(),
                revocation_impact: self.e2ee.revocation_impact.clone(),
                verifications: Arc::clone(&self.e2ee.verifications),
            },
            workspace_create_e2ee: self.workspace_create_e2ee,
            inbox_open: self.inbox_open,
            inbox_unread: self
                .workspace
                .pages
                .iter()
                .map(|page| page.comments.len())
                .sum::<usize>()
                + self
                    .workspace
                    .comments
                    .iter()
                    .filter(|comment| {
                        matches!(comment.parent, crate::model::ParentDto::Page { .. })
                    })
                    .count(),
            slash_for: self.slash_for.clone(),
            slash_actions: self.slash_actions,
            slash_pos: self.slash_pos,
            slash_query: self.slash_query.clone(),
            slash_dismissed: self.slash_dismissed.clone(),
            sidebar_customize: self.sidebar_customize,
            sidebar_menu: self.sidebar_menu.clone(),
            sidebar_layout: self.personal_sidebar_layout().clone(),
            sidebar_preset: self.sidebar_preset.clone(),
            workspaces: self.session.catalog().summaries(),
            workspace_dialog: self.workspace_dialog,
            workspace_name: self.workspace_name.clone(),
            workspace_icon: self.workspace_icon.clone(),
            workspace_icon_asset: self.workspace_icon_asset.clone(),
            new_tab_open: self.new_tab_open,
            new_tab_query: self.new_tab_query.clone(),
            new_tab_selected: self.new_tab_selected,
            shortcuts_open: self.shortcuts_open,
            highlight_pane: self.highlight_pane,
            filters: self.filters,
            icon_picker_open: self.icon_picker_open,
            icon_picker_tab: self.icon_picker_tab,
            icon_picker_query: self.icon_picker_query.clone(),
            icon_category: self.icon_category,
            icon_recent: self.icon_recent.clone(),
            custom_emoji_open: self.custom_emoji_open,
            custom_emoji_name: self.custom_emoji_name.clone(),
            custom_emoji_source: self.custom_emoji_source.clone(),
            custom_emoji_status: self.custom_emoji_status.clone(),
            upload_source: self.upload_source.clone(),
            upload_status: self.upload_status.clone(),
            discussion_page: self.discussion_page.clone(),
            editing_comment: self.editing_comment.clone(),
            open_comment_block: self.open_comment_block.clone(),
            open_comment_focus: self.open_comment_focus.clone(),
            hovered_comment: self.hovered_comment.clone(),
            page_comment_open: self.page_comment_open,
            page_actions_open: self.page_actions_open,
            page_status: self.page_status.clone(),
            comment_input: self.comment_input.clone(),
            reply_to: self.reply_to.clone(),
            inline_comment_input: self.inline_comment_input.clone(),
            version_history_open: self.version_history_open,
            versions: Arc::clone(&self.versions),
            version_selected: self.version_selected,
            available_offline,
            lock_page,
            workspace_menu_open: self.workspace_menu_open,
            app_menu_open: self.app_menu_open,
            compose_menu_open: self.compose_menu_open,
            grid_menu_open: self.grid_menu_open,
            drag_from: self.drag_from.clone(),
            drag_to: self.drag_to.clone(),
            drag_before: self.drag_before,
            focus_block: self.focus_block.clone(),
            focus_block_at_end: self.focus_block_at_end,
            page_selection: self.page_selection.clone(),
            block_text_selection: self.block_text_selection.clone(),
            block_toolbar_panel: self.block_toolbar_panel,
            inline_link_input: self.inline_link_input.clone(),
            inline_selection: self.inline_selection.clone(),
            inline_comment_attachment: self.inline_comment_attachment.clone(),
            inline_comment_status: self.inline_comment_status.clone(),
            inline_comment_mention_open: self.inline_comment_mention_open,
        }
    }

    fn find_block(&self, block_id: &str) -> Option<&Block> {
        self.workspace
            .pages
            .iter()
            .flat_map(|p| p.blocks.iter())
            .find(|b| b.id == block_id)
    }

    fn find_block_mut(&mut self, block_id: &str) -> Option<&mut Block> {
        self.workspace
            .pages
            .iter_mut()
            .filter(|p| p.editable())
            .flat_map(|p| p.blocks.iter_mut())
            .find(|b| b.id == block_id)
    }

    fn current_page_mut(&mut self) -> Option<&mut Page> {
        let id = self.current_page.clone();
        self.workspace.page_mut(&id)
    }

    fn editable_page_mut(&mut self) -> Option<&mut Page> {
        let id = self.current_page.clone();
        self.workspace.page_mut(&id).filter(|page| page.editable())
    }

    pub(super) fn close_overlays(&mut self) {
        self.ai_chat.open = false;
        self.search.open = false;
        self.settings.open = false;
        self.child_page_draft = None;
        self.settings.dictionary_draft = None;
        self.sidebar_preset = None;
        self.sidebar_menu = None;
        self.sharing.open = false;
        self.inbox_open = false;
        self.slash_for = None;
        self.image_viewer = None;
        self.video_viewer = None;
        self.new_tab_open = false;
        self.shortcuts_open = false;
        self.icon_picker_open = false;
        self.page_actions_open = false;
        self.version_history_open = false;
        self.onboarding_open = false;
        self.templates_open = false;
        self.drag_from = None;
        self.drag_to = None;
        self.page_selection.clear();
        self.block_text_selection = None;
        self.block_toolbar_panel = None;
        self.inline_selection = None;
        self.compose_menu_open = false;
        self.peek_page = None;
        self.peek_mode = PeekMode::default();
        self.discussion_page = None;
        self.editing_comment = None;
        self.open_comment_block = None;
        self.open_comment_focus = None;
        self.hovered_comment = None;
        self.page_comment_open = false;
        self.reply_to = None;
    }

    /// Add `id` as a new active tab (the "+" / Ctrl+T / Ctrl+Enter behaviour).
    fn open_in_tab(&mut self, id: String) {
        self.tabs.push(id.clone());
        self.active_tab = self.tabs.len() - 1;
        self.current_page = id.clone();
        self.library_open = false;
        self.comment_input.clear();
        self.reply_to = None;
        self.inline_comment_block = None;
        self.inline_comment_input.clear();
        self.page_status = None;
        self.page_selection.clear();
        self.block_text_selection = None;
        self.block_toolbar_panel = None;
        self.inline_selection = None;
        self.push_history(id);
    }

    pub(super) fn poll_ai(&mut self) {
        if let Some(status) = self
            .ai
            .status_slot
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
        {
            if !status.can_generate(&self.ai.config.model)
                && let Some(first) = status.models.first()
            {
                self.ai.config.model = first.clone();
            }
            self.ai.status = status;
            self.ai.checking = false;
        }
        use super::app::AiEvent;
        use std::sync::mpsc::TryRecvError;
        while let Some(events) = &self.ai.events {
            let result = match events.try_recv() {
                Ok(AiEvent::Progress(progress)) => {
                    self.ai.progress = Some(progress);
                    continue;
                }
                Ok(AiEvent::Complete(result)) => result,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    Err(crate::i18n::ui_text("The model test stopped unexpectedly."))
                }
            };
            self.ai.clear_result();
            match result {
                Ok(answer) => self.ai.answer = Some(answer),
                Err(error) => self.ai.error = Some(error),
            }
        }
    }

    pub(super) fn command_for_action(&self, action: Action) -> Command {
        use Action::*;
        match action {
            NewTab | NewWindow => Command::OpenNewTab,
            ReopenClosedTab => Command::ReopenClosedTab,
            CloseTab => Command::CloseTab(self.active_tab),
            Exit => Command::WindowClose,
            NewPage => Command::NewPage(None),
            Undo => Command::Undo,
            Redo => Command::Redo,
            CopyLink => Command::CopyLink,
            CopyPageName => Command::CopyPageName,
            Reload | ForceReload => Command::Reload,
            ToggleSidebar => Command::Sidebar(SidebarCmd::Toggle),
            ZoomIn => Command::ZoomIn,
            ZoomOut => Command::ZoomOut,
            ZoomReset => Command::ZoomReset,
            ToggleFullscreen => Command::ToggleFullscreen,
            GoBack => Command::GoBack,
            GoForward => Command::GoForward,
            SidebarTab(index) => self
                .personal_sidebar_layout()
                .tabs
                .get(index)
                .map_or(Command::NoOp, |tab| {
                    Command::Sidebar(SidebarCmd::SwitchTab(tab.id.clone()))
                }),
            Minimize => Command::WindowMinimize,
            PreviousTab => Command::PreviousTab,
            NextTab => Command::NextTab,
            OpenShortcuts => Command::OpenShortcuts,
            QuickSearch => Command::Search(SearchCommand::ToggleSearch),
            CommandSearch | FindInPage | MoveTo => Command::Search(SearchCommand::OpenSearch),
            ToggleTheme => Command::ToggleTheme,
            AskAi => Command::Ai(AiCommand::OpenAiChat),
            Duplicate => Command::DuplicatePage,
            GoUpLevel => Command::GoUpLevel,
            OpenSettings => Command::OpenSettings,
            OpenInNewTab | Confirm => Command::ActivateSelectedNewTab,
            CloseOverlay if self.video_viewer.is_some() => Command::CloseVideoViewer,
            CloseOverlay if self.image_viewer.is_some() => Command::CloseImageViewer,
            CloseOverlay => Command::CloseAll,
            NextChoice => Command::MoveNewTabSelection(1),
            PreviousChoice => Command::MoveNewTabSelection(-1),
        }
    }

    fn page_locked(&self) -> bool {
        self.workspace
            .page(&self.current_page)
            .is_some_and(|p| !p.editable())
    }

    /// Refresh the member directory and the general-access level for the
    /// current page (spec-023).
    fn refresh_share(&mut self) {
        self.refresh_members();
        let page_id = self.current_page.clone();
        if self.sharing.general_access_page.as_ref() != Some(&page_id) {
            self.sharing.general_access = crate::collab::Access::None;
            self.sharing.general_access_page = Some(page_id.clone());
        }
        if let Some(worker) = &self.remote.worker {
            worker.send(super::remote_worker::RemoteCommand::PageShares(page_id));
        } else if let Ok(shares) = self.session.client_mut().list_shares(Some(&page_id)) {
            self.sharing.general_access = general_access(&shares, &page_id);
        }
    }

    /// Save the current page as a workspace custom template (spec-358 UI).
    fn save_current_page_as_template(&mut self) {
        let Some(page) = self.workspace.page(&self.current_page).cloned() else {
            self.page_status = Some(crate::i18n::ui_text("Select a page first."));
            return;
        };
        let title = page.title.trim();
        let name = if title.is_empty() {
            "Untitled template".to_string()
        } else {
            format!("{title} template")
        };
        match self
            .session
            .client_mut()
            .create_template_v2(&name, "", &page.id)
        {
            Ok(_) => {
                if let Ok(templates) = self.session.client_mut().list_templates_v2("") {
                    self.workspace.settings.custom_templates = templates;
                }
                self.page_status = Some(crate::i18n::ui_text("Template saved."));
            }
            Err(error) => self.page_status = Some(error.to_string()),
        }
    }

    fn apply_custom_template(&mut self, template_id: &str) {
        match self.session.client_mut().apply_template_v2(template_id) {
            Ok(page) => {
                let id = page.id.clone();
                let _ = self.workspace.add_page(page);
                self.current_page = id.clone();
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    *tab = id.clone();
                }
                self.templates_open = false;
                self.push_history(id);
            }
            Err(error) => self.page_status = Some(error.to_string()),
        }
    }

    fn delete_custom_template(&mut self, template_id: &str) {
        match self.session.client_mut().delete_template_v2(template_id) {
            Ok(_) => {
                if let Ok(templates) = self.session.client_mut().list_templates_v2("") {
                    self.workspace.settings.custom_templates = templates;
                }
            }
            Err(error) => self.page_status = Some(error.to_string()),
        }
    }

    /// Create a page from a starter template and open it in the active tab.
    fn apply_template(&mut self, template_id: &str) {
        let Some(template) = templates::find(template_id) else {
            return;
        };
        let id = Uuid::new_v4().to_string();
        let page = template.to_page(id.clone());
        if self.workspace.add_page(page).is_ok() {
            self.current_page = id.clone();
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                *tab = id.clone();
            }
            self.library_open = false;
            self.onboarding_open = false;
            self.templates_open = false;
            self.push_history(id);
        }
    }

    /// Refresh the member directory used by Share and Settings → People.
    pub(super) fn refresh_members(&mut self) {
        use super::people::DirectoryStatus;
        if let Some(worker) = &self.remote.worker {
            if matches!(self.sharing.directory_status, DirectoryStatus::Loading) {
                return;
            }
            self.sharing.directory_status =
                if worker.send(super::remote_worker::RemoteCommand::Members) {
                    DirectoryStatus::Loading
                } else {
                    DirectoryStatus::Failed(crate::i18n::ui_text("The server is busy. Try again."))
                };
        } else {
            let result = self
                .session
                .client_mut()
                .list_members()
                .map_err(|error| error.to_string());
            self.finish_members(result);
        }
    }

    fn finish_members(&mut self, result: Result<Vec<crate::collab::Member>, String>) {
        use super::people::DirectoryStatus;
        match result {
            Ok(members) => {
                self.sharing.directory_status = DirectoryStatus::Ready;
                self.library_owner = members
                    .iter()
                    .find(|member| member.role == Role::Owner)
                    .map(|member| member.name.clone())
                    .unwrap_or_default();
                self.sharing.members = Arc::new(members);
            }
            Err(error) => self.sharing.directory_status = DirectoryStatus::Failed(error),
        }
    }

    /// Refresh the Library filters and owner label (spec-024).
    fn update_sidebar_shares(&mut self, shares: &[crate::collab::Share]) {
        self.library_shared = Arc::new(
            shares
                .iter()
                .filter(|share| share.page_id != "*" && share.access != crate::collab::Access::None)
                .map(|share| share.page_id.clone())
                .collect(),
        );
    }

    fn refresh_sidebar_shares(&mut self) {
        if let Some(worker) = &self.remote.worker {
            worker.send(super::remote_worker::RemoteCommand::SidebarShares);
        } else if let Ok(shares) = self.session.client_mut().list_shares(None) {
            self.update_sidebar_shares(&shares);
        }
    }

    fn refresh_library(&mut self) {
        self.refresh_sidebar_shares();
        self.refresh_members();
    }

    /// Persist the difference between the last committed state and the
    /// current workspace. Single-page edits use `PATCH`; structural changes
    /// use the full snapshot fallback. The debounce window keeps rapid typing
    /// from sending one request per frame (spec-020).
    pub(super) fn commit_edits(&mut self, now: f64, force: bool) {
        let _span = tracing::trace_span!("ui.commit_edits").entered();
        if !crate::model::ConflictPolicy::autosave_allowed(self.confirmation.conflicts()) {
            self.editing_cycle
                .record_conflicts(self.confirmation.conflicts().len());
            // Conflict resolution is explicit: never auto-write a draft over
            // a confirmed remote field until the user chooses (spec 0799).
            self.pending_edits.waiting();
            return;
        }
        self.editing_cycle
            .observe_draft(!self.last_committed.diff(&self.workspace).is_empty());
        if !self.editing_cycle.autosave_allowed() {
            self.pending_edits.waiting();
            return;
        }
        if self.remote.is_remote() {
            self.flush_pending_crdt();
        }
        if self.remote.is_remote()
            && (self.remote_commit_busy()
                || (self.shutdown.is_active()
                    && (self.remote.crdt_updates_in_flight > 0 || !self.pending_crdt.is_empty())))
        {
            return;
        }
        let diff = self.last_committed.diff(&self.workspace);
        if diff.is_empty() {
            self.pending_edits.flushed();
            return;
        }

        self.pending_edits.observe(&diff, now);
        if force {
            self.pending_edits.force();
        }
        if !self.pending_edits.should_flush(now) {
            return;
        }

        let mut plan = plan_for(&diff);
        if self.remote.is_remote() {
            if self.remote_commit_busy() {
                return;
            }
            if !self.shutdown.is_active() && self.try_dispatch_crdt_commit(&diff) {
                return;
            }
            if self.text_only_diff(&diff)
                && (!self.pending_crdt.is_empty()
                    || self.remote.crdt_sync_in_flight.is_some()
                    || self.remote.crdt_updates_in_flight > 0)
            {
                // A text edit failed while offline or is being rebased after a
                // checkpoint reset. Wait for the CRDT retry/recovery instead of
                // replacing the whole page over REST and clobbering remote text.
                return;
            }
            self.dispatch_plan(&plan);
            self.pending_edits.waiting();
            return;
        }
        if matches!(plan, CommitPlan::Replace)
            && self.screenshot.is_none()
            && self.storage_mode == crate::app::desktop_session::DesktopStorageMode::Persistent
        {
            self.submit_editor_snapshot(now);
            return;
        }
        let available = match self.session.client().api() {
            crate::app::DesktopApi::Local(server) => server.persistence_write_slots(),
            crate::app::DesktopApi::Remote(_) => {
                unreachable!("the remote edit path returned above")
            }
        };
        if available == 0 {
            return;
        }
        let complete = if let CommitPlan::Update(ids) = &mut plan {
            let complete = ids.len() <= available;
            ids.truncate(available);
            complete
        } else {
            true
        };

        let outcome = execute_plan_report(self.session.client_mut(), &self.workspace, &plan);
        for saved in &outcome.saved {
            if let Some(slot) = self.workspace.page_mut(&saved.id) {
                *slot = saved.clone();
            }
        }
        // A successful incremental PATCH advances the server revision. The
        // local editor secondarily reads the authoritative revision and
        // content digest after its own in-process write (specs 0755/0761).
        self.apply_confirmed_local_revision();
        if outcome.failure.is_some() || !complete {
            for id in outcome.committed {
                if let (Some(saved), Some(baseline)) = (
                    self.workspace.page(&id),
                    self.last_committed.page_mut_untracked(&id),
                ) {
                    *baseline = saved.clone();
                }
            }
            if let Some(error) = outcome.failure {
                self.report_save_error(&error);
                self.pending_edits.waiting();
                self.pending_edits.mark(now);
            }
        } else {
            self.saves.request_error = None;
            self.last_committed = self.workspace.clone();
            self.pending_edits.flushed();
            if matches!(plan, CommitPlan::Replace) {
                self.persist_catalog();
            }
        }
    }

    fn submit_editor_snapshot(&mut self, now: f64) {
        use crate::app::desktop_session::DesktopSession;

        let snapshot = self.workspace.clone();
        match DesktopSession::submit_workspace_snapshot(self.session.client_mut(), snapshot) {
            Ok(accepted) => {
                self.workspace.version = accepted.version;
                self.workspace.revision_digest = accepted.revision_digest.clone();
                for page in &accepted.pages {
                    if let Some(local) = self.workspace.page_mut(&page.id) {
                        local.edit_revision = page.edit_revision;
                    }
                }
                self.last_committed = accepted.clone();
                self.saves.catalog_candidate = Some(accepted);
                self.saves.request_error = None;
                self.pending_edits.flushed();
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(error) => {
                self.report_save_error(&error);
                self.pending_edits.waiting();
                self.pending_edits.mark(now);
            }
        }
    }

    /// Apply one confirmed revision/content digest to both the active and
    /// baseline workspace copies without touching content (spec 0761).
    pub(super) fn set_confirmed_workspace_revision(
        &mut self,
        version: u64,
        revision_digest: String,
    ) {
        self.workspace.version = version;
        self.workspace.revision_digest = revision_digest.clone();
        self.last_committed.version = version;
        self.last_committed.revision_digest = revision_digest;
    }

    /// Learn the revision and content digest produced by a successful local
    /// in-process mutation (specs 0761/0765).
    pub(super) fn apply_confirmed_local_revision(&mut self) {
        if let crate::app::DesktopApi::Local(server) = self.session.client().api() {
            let version = server.workspace.version;
            let digest = server.workspace.revision_digest.clone();
            self.set_confirmed_workspace_revision(version, digest);
        }
    }

    pub(super) fn confirm_catalog_revision(&mut self, revision: crate::server::DurableRevision) {
        if self
            .saves
            .catalog_candidate
            .as_ref()
            .is_some_and(|candidate| candidate.version <= revision.workspace_version)
            && let Some(snapshot) = self.saves.catalog_candidate.take()
        {
            self.session.catalog_mut().submit_active(&snapshot);
        }
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn sync_crdt(&mut self) {
        if self.collaboration.page != self.current_page
            && let Some(page) = self.workspace.page(&self.current_page).cloned()
        {
            self.collaboration.page = self.current_page.clone();
            self.collaboration.last_awareness = None;
            self.collaboration.crdt.open_empty(&self.current_page);
            if self.remote.is_remote() {
                if !self.dispatch_crdt_sync(self.current_page.clone()) {
                    self.collaboration
                        .crdt
                        .open_page_with_workspace(&page, &self.workspace);
                }
            } else if let Ok(outcome) =
                self.session
                    .client_mut()
                    .crdt_sync_detailed(&self.current_page, None, None)
                && {
                    self.collaboration.crdt.set_generation(outcome.generation);
                    self.collaboration
                        .crdt
                        .apply_update(&outcome.update)
                        .is_ok()
                }
            {
                self.collaboration.crdt.baseline_page(&page);
                self.project_crdt_page();
            } else {
                self.collaboration
                    .crdt
                    .open_page_with_workspace(&page, &self.workspace);
            }
        }

        let mut messages = Vec::new();
        if let Some(receiver) = &mut self.collaboration.receiver {
            while let Ok(message) = receiver.try_recv() {
                messages.push(message);
            }
        }
        for message in messages {
            match message {
                ServerMessage::CrdtUpdate { page_id, update } => {
                    if page_id == self.collaboration.page
                        && let Ok(bytes) = BASE64.decode(update)
                        && self.collaboration.crdt.apply_update(&bytes).is_ok()
                    {
                        self.project_crdt_page();
                    }
                }
                ServerMessage::CrdtSync {
                    page_id,
                    update,
                    generation,
                    reset_required,
                    ..
                } => {
                    if page_id == self.collaboration.page
                        && let Ok(bytes) = BASE64.decode(update)
                    {
                        if reset_required || generation != self.collaboration.crdt.generation() {
                            self.recover_crdt_reset(&page_id, &bytes, generation);
                        } else {
                            self.collaboration.crdt.set_generation(generation);
                            if self.collaboration.crdt.apply_update(&bytes).is_ok() {
                                self.project_crdt_page();
                            }
                        }
                    }
                }
                ServerMessage::CrdtReset {
                    page_id,
                    update,
                    generation,
                } => {
                    if page_id == self.collaboration.page
                        && let Ok(bytes) = BASE64.decode(update)
                    {
                        self.recover_crdt_reset(&page_id, &bytes, generation);
                    }
                }
                ServerMessage::Awareness { members } => {
                    self.collaboration.remote_awareness = Arc::new(
                        members
                            .into_iter()
                            .filter(|member| member.session_id != self.collaboration.session)
                            .collect(),
                    );
                }
                ServerMessage::AwarenessDelta { updated, removed } => {
                    let mut members: Vec<Awareness> =
                        (*self.collaboration.remote_awareness).clone();
                    members.retain(|member| !removed.contains(&member.session_id));
                    for awareness in updated {
                        if awareness.session_id == self.collaboration.session {
                            continue;
                        }
                        members.retain(|member| member.session_id != awareness.session_id);
                        members.push(awareness);
                    }
                    self.collaboration.remote_awareness = Arc::new(members);
                }
                ServerMessage::CommentCreated {
                    page_id,
                    actor,
                    comment_id,
                } => {
                    if self.remote.is_remote() {
                        // The server excludes the caller and checks page access before sending.
                        if let Some(worker) = self.remote.worker.as_ref() {
                            worker.send(super::remote_worker::RemoteCommand::FetchComment {
                                id: comment_id,
                            });
                        }
                        self.notifications.comment(page_id);
                    } else if actor != self.current_member_id() {
                        self.notifications.comment(page_id);
                    }
                }
                _ => {}
            }
        }
    }

    /// Save the active workspace snapshot and catalog to disk (spec-058).
    pub(super) fn persist_catalog(&mut self) {
        if self.storage_mode != crate::app::desktop_session::DesktopStorageMode::Persistent {
            return;
        }
        // A synchronous replacement already made this newer
        // baseline durable. An earlier receipt must not republish older data.
        self.saves.catalog_candidate = None;
        self.session
            .catalog_mut()
            .submit_active(&self.last_committed);
    }

    pub(super) fn report_save_error(&mut self, error: &impl std::fmt::Display) {
        let message = error.to_string();
        if self.saves.request_error.as_ref() != Some(&message) {
            tracing::warn!(%error, "could not save desktop edits");
        }
        self.saves.request_error = Some(message);
    }

    /// Apply a checkpoint reset while preserving local block text edits made
    /// against the retired generation; rebased edits are dispatched with the
    /// new generation (spec 566).
    fn recover_crdt_reset(&mut self, page_id: &str, server_update: &[u8], generation: u64) -> bool {
        let Some(local_page) = self.workspace.page(page_id).cloned() else {
            self.collaboration.crdt.open_empty(page_id);
            self.collaboration.crdt.set_generation(generation);
            return self.collaboration.crdt.apply_update(server_update).is_ok();
        };
        let base_page = self
            .last_committed
            .page(page_id)
            .cloned()
            .unwrap_or_else(|| local_page.clone());
        let Ok(rebase) = self.collaboration.crdt.rebase_after_reset(
            server_update,
            generation,
            &base_page,
            &local_page,
        ) else {
            self.collaboration.crdt.open_empty(page_id);
            self.collaboration.crdt.set_generation(generation);
            if self.collaboration.crdt.apply_update(server_update).is_ok() {
                if let Some(page) = self.workspace.page(page_id).cloned() {
                    self.collaboration.crdt.baseline_page(&page);
                }
                self.project_crdt_page();
                return true;
            }
            return false;
        };
        if let Some(slot) = self.workspace.page_mut(page_id) {
            *slot = rebase.page.clone();
        }
        if let Some(slot) = self.last_committed.page_mut(page_id) {
            *slot = rebase.server_page.clone();
        }
        crate::model::rebase_comments_between_pages(
            &mut self.workspace.comments,
            &local_page,
            &rebase.page,
        );
        self.last_committed.comments = self.workspace.comments.clone();
        if self
            .collaboration
            .crdt
            .project_rows(&mut self.workspace)
            .is_ok()
        {
            self.last_committed.data_sources = self.workspace.data_sources.clone();
        }
        self.comments.borrow_mut().invalidate();
        for edit in rebase.edits {
            self.dispatch_crdt_update(
                page_id.to_string(),
                edit.block_id,
                edit.text,
                edit.update,
                generation,
                false,
            );
        }
        if let Some(update) = rebase.other_update {
            self.dispatch_crdt_update(
                page_id.to_string(),
                String::new(),
                String::new(),
                update,
                generation,
                false,
            );
        }
        if !rebase.conflicts.is_empty() {
            tracing::warn!(
                page = page_id,
                conflicts = rebase.conflicts.len(),
                "offline edits merged with explicit conflicts"
            );
        }
        true
    }

    fn project_crdt_page(&mut self) {
        let page_id = self.collaboration.page.clone();
        let before = self.workspace.page(&page_id).cloned();
        if let Some(mut page) = self.workspace.page(&page_id).cloned()
            && self.collaboration.crdt.project_page(&mut page).is_ok()
        {
            if let Some(previous) = &before {
                crate::model::rebase_comments_between_pages(
                    &mut self.workspace.comments,
                    previous,
                    &page,
                );
                self.last_committed.comments = self.workspace.comments.clone();
            }
            if let Some(slot) = self.workspace.page_mut(&page_id) {
                *slot = page.clone();
            }
            if let Some(committed) = self.last_committed.page_mut(&page_id) {
                *committed = page;
            }
            self.comments.borrow_mut().invalidate();
        }
        if self
            .collaboration
            .crdt
            .project_rows(&mut self.workspace)
            .is_ok()
        {
            self.last_committed.data_sources = self.workspace.data_sources.clone();
        }
    }

    pub(super) fn apply_commands(
        &mut self,
        mut commands: Vec<Command>,
        ctx: &egui::Context,
        frame_before: Option<super::undo::UndoCapture>,
        editor_interaction: bool,
    ) {
        let _span = tracing::trace_span!("ui.apply_commands").entered();
        let now = ctx.input(|i| i.time);
        let force_flush = commands.iter().any(Command::forces_flush);
        let closing = commands.iter().any(|command| {
            matches!(command, Command::WindowClose)
                || matches!(command, Command::CloseTab(_)) && self.tabs.len() <= 1
        });
        if force_flush && !closing {
            self.commit_edits(now, true);
        }

        let session = self.collaboration.session.clone();
        let mut had_undo_redo = false;
        let mut index = 0;
        while index < commands.len() {
            // Take the command instead of cloning it: editing commands carry
            // the whole block text, so a clone per frame was measurable
            // (spec-182). Handlers may still push follow-up commands.
            let command = std::mem::replace(&mut commands[index], Command::NoOp);
            let locked = self.page_locked();
            let blocked = locked && command.blocked_when_locked();
            if blocked {
                index += 1;
                continue;
            }
            match command.family() {
                CommandFamily::Navigation => self.apply_navigation(command, ctx, &mut commands),
                CommandFamily::Library => self.apply_library(command),
                CommandFamily::Sharing => self.apply_sharing(command),
                CommandFamily::Blocks => self.apply_blocks(command, ctx),
                CommandFamily::Workspace => had_undo_redo |= self.apply_workspace(command, ctx),
                CommandFamily::Tabs => self.apply_tabs(command, ctx, &mut commands),
                CommandFamily::Ai => {
                    let Command::Ai(command) = command else {
                        unreachable!()
                    };
                    self.apply_ai(command);
                }
                CommandFamily::Search => {
                    let Command::Search(command) = command else {
                        unreachable!()
                    };
                    self.apply_search(command);
                }
                CommandFamily::Settings => self.apply_settings(command),
                CommandFamily::E2ee => self.apply_e2ee(command, ctx),
                CommandFamily::PageActions => self.apply_page_actions(command, ctx),
                CommandFamily::Crdt => self.apply_crdt(command),
                CommandFamily::Server => {
                    let Command::Server(command) = command else {
                        unreachable!()
                    };
                    self.apply_server(command);
                }
                CommandFamily::NoOp => {}
            }
            if self.collaboration.session != session {
                return;
            }
            index += 1;
        }

        if !self.settings.open || self.settings.page != "Server" {
            self.server.credentials = Default::default();
        }

        let workspace_may_have_changed = editor_interaction || frame_before.is_some();
        if let Some(capture) = frame_before
            && !had_undo_redo
            && let Some(entry) = super::undo::UndoEntry::from_capture(capture, &self.workspace)
        {
            self.undo_stack.push(entry);
            if self.undo_stack.len() > 60 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
        }

        if self.pending_reload {
            self.commit_edits(now, true);
            if !self.pending_edits.is_pending()
                && let Ok(workspace) = self.session.client_mut().workspace()
            {
                self.workspace = workspace;
                self.comments.borrow_mut().invalidate();
                self.last_committed = self.workspace.clone();
                self.pending_edits.flushed();
                if self.workspace.page(&self.current_page).is_none() {
                    self.current_page = self
                        .workspace
                        .pages
                        .first()
                        .map(|p| p.id.clone())
                        .unwrap_or_default();
                }
            }
            if !self.pending_edits.is_pending() {
                self.pending_reload = false;
            }
        }

        if workspace_may_have_changed || self.pending_edits.is_pending() {
            self.commit_edits(now, false);
        }
        self.retry_pending_duplicate_page(now);
        if self.pending_duplicate_page.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if self.shutdown.is_active() {
            ctx.request_repaint();
        }
        if self.pending_edits.is_pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn push_history(&mut self, id: String) {
        if self.nav_history.get(self.nav_pos) == Some(&id) {
            return;
        }
        self.nav_history.truncate(self.nav_pos + 1);
        self.nav_history.push(id);
        self.nav_pos = self.nav_history.len() - 1;
    }
}
