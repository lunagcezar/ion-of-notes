//! Command family: navigation.

use crate::model::PageDraft;
use crate::templates;

use super::super::app::IonOfNotesApp;
use super::super::commands::{Command, PeekMode, SidebarCmd};
impl IonOfNotesApp {
    fn create_page(&mut self, parent: Option<String>, title: String, open: PeekMode) {
        let draft = PageDraft {
            title,
            icon: String::new(),
            parent,
        };
        if self.remote.is_remote() && self.dispatch_create_page(draft.clone(), open) {
            return;
        }
        match self.session.client_mut().create_page(&draft) {
            Ok(page) => self.finish_created_page(page, open),
            Err(error) => self.page_creation_failed(open, error.to_string()),
        }
    }

    pub(super) fn page_creation_failed(&mut self, open: PeekMode, error: String) {
        if open == PeekMode::Center
            && let Some(draft) = &mut self.child_page_draft
        {
            draft.creating = false;
        }
        self.page_status = Some(error);
    }

    pub(super) fn finish_created_page(&mut self, page: crate::model::Page, open: PeekMode) {
        let id = page.id.clone();
        match open {
            PeekMode::NewTab => self.open_in_tab(id),
            PeekMode::Center => {
                self.child_page_draft = None;
                if let Some(parent) = &page.parent {
                    std::sync::Arc::make_mut(&mut self.expanded).insert(parent.clone());
                }
                if self.workspace.page(&id).is_none() {
                    let _ = self.workspace.add_page(page.clone());
                    let _ = self.last_committed.add_page(page);
                }
                self.peek_page = Some(id);
                self.peek_mode = PeekMode::Center;
            }
            _ => {
                self.current_page = id.clone();
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    *tab = id.clone();
                }
                self.library_open = false;
                self.close_overlays();
                self.push_history(id);
            }
        }
        self.apply_confirmed_local_revision();
        self.pending_reload = true;
    }

    pub(super) fn apply_navigation(
        &mut self,
        command: Command,
        ctx: &egui::Context,
        commands: &mut Vec<Command>,
    ) {
        match command {
            Command::SelectPage(id) => {
                self.current_page = id.clone();
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    *tab = id.clone();
                }
                self.library_open = false;
                self.close_overlays();
                self.comment_input.clear();
                self.page_status = None;
                self.push_history(id);
            }
            Command::NewPage(parent) => {
                self.create_page(parent, "Untitled".to_owned(), PeekMode::FullPage)
            }
            Command::BeginChildPage(parent) => {
                if self
                    .workspace
                    .page(&parent)
                    .is_some_and(|page| !page.locked && !page.trashed && !page.archived)
                {
                    self.close_overlays();
                    self.page_status = None;
                    self.child_page_draft = Some(super::super::app::ChildPageDraft {
                        parent,
                        creating: false,
                    });
                    ctx.data_mut(|data| {
                        data.remove::<String>(egui::Id::unique("child_page_title"))
                    });
                    ctx.data_mut(|data| data.remove::<bool>(egui::Id::unique("child_page_focus")));
                }
            }
            Command::ConfirmSidebarChild(title) => {
                if let Some(draft) = self
                    .child_page_draft
                    .as_mut()
                    .filter(|draft| !draft.creating)
                {
                    let parent = draft.parent.clone();
                    if self
                        .workspace
                        .page(&parent)
                        .is_some_and(|page| !page.locked && !page.trashed && !page.archived)
                    {
                        draft.creating = true;
                        self.page_status = None;
                        let title = title.trim();
                        self.create_page(
                            Some(parent),
                            if title.is_empty() {
                                "Untitled".to_owned()
                            } else {
                                title.to_owned()
                            },
                            PeekMode::Center,
                        );
                    } else {
                        self.page_status =
                            Some("The parent page is no longer available for editing.".to_owned());
                    }
                }
            }
            Command::CancelSidebarChild => {
                if self
                    .child_page_draft
                    .as_ref()
                    .is_some_and(|draft| !draft.creating)
                {
                    self.child_page_draft = None;
                    self.page_status = None;
                }
            }
            Command::DeletePage(id) => {
                let trashed = self.workspace.trash_page(&id);
                if trashed.is_empty() {
                    return;
                }
                if trashed.contains(&self.current_page) {
                    let next = self
                        .workspace
                        .pages
                        .iter()
                        .find(|page| !page.trashed && !page.archived)
                        .map(|page| page.id.clone())
                        .unwrap_or_default();
                    self.current_page = next.clone();
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        *tab = next.clone();
                    }
                    if !next.is_empty() {
                        self.push_history(next);
                    }
                }
            }
            Command::RestorePage(id) => {
                self.workspace.restore_page(&id);
            }
            Command::MovePage { id, parent } => {
                if self.remote.is_remote() {
                    match self
                        .session
                        .client_mut()
                        .move_page_v2(&id, parent.as_deref())
                    {
                        Ok(page) => {
                            if let Some(slot) = self.workspace.page_mut(&id) {
                                *slot = page.clone();
                            }
                            if let Some(slot) = self.last_committed.page_mut(&id) {
                                *slot = page;
                            }
                            self.pending_reload = true;
                            self.page_status = Some(crate::i18n::ui_text("Page moved."));
                        }
                        Err(error) => self.page_status = Some(error.to_string()),
                    }
                } else if !self.workspace.move_page(&id, parent.as_deref()) {
                    self.page_status = Some(crate::i18n::ui_text(
                        "A page cannot be moved under itself or its descendants.",
                    ));
                }
            }
            Command::Sidebar(SidebarCmd::ToggleExpand(id)) => {
                let expanded = std::sync::Arc::make_mut(&mut self.expanded);
                if !expanded.insert(id.clone()) {
                    expanded.remove(&id);
                }
            }
            Command::Sidebar(SidebarCmd::ToggleFavorite(id)) => {
                if let Some(page) = self.workspace.page_mut(&id) {
                    page.favorite = !page.favorite;
                }
            }
            Command::OpenSettings => {
                self.close_overlays();
                self.settings.open = true;
                self.settings.status = None;
                if self.settings.page == "People" {
                    self.refresh_members();
                }
            }
            Command::CloseSettings => {
                if self.settings.people.busy && self.settings.people.dialog.is_some() {
                    return;
                }
                self.settings.people = Default::default();
                self.settings.open = false;
                self.sidebar_preset = None;
                self.sidebar_menu = None;
                self.settings.dictionary_draft = None;
                self.account.view.confirm_open = false;
                self.account.view.confirmation.clear();
            }
            Command::OpenOnboarding => {
                self.close_overlays();
                self.onboarding_open = true;
            }
            Command::ChooseInitialWorkspace(choice) => {
                use crate::ui::commands::{InitialWorkspaceChoice, SignInStep};
                match choice {
                    InitialWorkspaceChoice::Local => {
                        self.first_run_setup = false;
                        self.sign_in_step = SignInStep::Choice;
                        self.request_server_disconnect();
                    }
                    InitialWorkspaceChoice::Anonymous => {
                        self.invalidate_connection_request();
                        self.first_run_setup = false;
                        self.sign_in_step = SignInStep::Choice;
                    }
                    InitialWorkspaceChoice::SelfHosted => {
                        self.invalidate_connection_request();
                        self.server.status = None;
                        self.sign_in_step = SignInStep::Server;
                    }
                }
            }
            Command::CloseOnboarding => {
                self.onboarding_open = false;
                self.workspace.settings.onboarding_completed = true;
            }
            Command::CompleteOnboarding(purpose) => {
                self.workspace.settings.onboarding_completed = true;
                self.workspace.settings.workspace_purpose = Some(purpose.clone());
                self.onboarding_open = false;
                if let Some(template) = templates::template_for_purpose(&purpose) {
                    self.apply_template(template.id);
                }
            }
            Command::OpenTemplates => {
                self.close_overlays();
                self.templates_open = true;
            }
            Command::CloseTemplates => self.templates_open = false,
            Command::ApplyTemplate(id) => self.apply_template(&id),
            Command::SaveCurrentPageAsTemplate => self.save_current_page_as_template(),
            Command::ApplyCustomTemplate(id) => self.apply_custom_template(&id),
            Command::DeleteCustomTemplate(id) => self.delete_custom_template(&id),
            Command::ToggleTheme => {
                use super::super::device_preferences::ThemeChoice;
                let mut device = self.settings.device.clone();
                device.theme = if self.settings.dark {
                    ThemeChoice::Light
                } else {
                    ThemeChoice::Dark
                };
                self.set_device_preferences(device);
            }
            Command::Sidebar(SidebarCmd::Toggle) => self.sidebar_open = !self.sidebar_open,
            Command::SetDatabaseDisplay(display) => self.settings.database_display = display,
            Command::GoBack => {
                if self.nav_pos > 0 {
                    self.nav_pos -= 1;
                    self.current_page = self.nav_history[self.nav_pos].clone();
                    self.library_open = false;
                    self.close_overlays();
                }
            }
            Command::GoForward => {
                if self.nav_pos + 1 < self.nav_history.len() {
                    self.nav_pos += 1;
                    self.current_page = self.nav_history[self.nav_pos].clone();
                    self.library_open = false;
                    self.close_overlays();
                }
            }
            Command::GoUpLevel => {
                let parent = self
                    .workspace
                    .page(&self.current_page)
                    .and_then(|p| p.parent.clone());
                if let Some(parent) = parent {
                    commands.push(Command::SelectPage(parent));
                }
            }
            Command::WindowMinimize => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            Command::WindowMaximize => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            Command::WindowClose => {
                self.request_close(ctx);
            }
            Command::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
            }
            Command::ToggleHighlightPane => self.highlight_pane = !self.highlight_pane,
            Command::ToggleFilters => self.filters = !self.filters,
            other => debug_assert!(false, "unexpected navigation command: {other:?}"),
        }
    }
}
