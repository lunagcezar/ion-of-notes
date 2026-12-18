//! Settings People state and operations shared by local and remote transports.

use super::app::IonOfNotesApp;
use super::commands::Command;
use super::invite::{is_valid_email, parse_invite_emails};
use super::palette::Palette;
use super::remote_worker::RemoteCommand;
use crate::client::Client;
use crate::collab::{Member, Role, WorkspaceInvitation, WorkspaceInvitationInput};
use crate::server::RequestTransport;
use std::sync::Arc;

#[derive(Clone, Default)]
pub(super) enum DirectoryStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

impl DirectoryStatus {
    pub(super) fn render(
        &self,
        ui: &mut egui::Ui,
        empty: bool,
        palette: &Palette,
        commands: &mut Vec<Command>,
    ) {
        let text = crate::i18n::ui_text;
        match self {
            Self::Loading => {
                ui.label(text("Loading workspace members…"));
            }
            Self::Ready if empty => {
                ui.label(text("No workspace members."));
            }
            Self::Failed(detail) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(text("Could not load workspace members."))
                        .on_hover_text(detail);
                    if super::widgets::action_button(
                        ui,
                        &text("Retry directory"),
                        super::widgets::ButtonStyle::Small,
                        None,
                        palette,
                    )
                    .clicked()
                    {
                        commands.push(Command::People(PeopleAction::RefreshDirectory));
                    }
                });
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct InviteDraft {
    pub addresses: String,
    pub role: Role,
    pub message: String,
}

impl InviteDraft {
    pub fn invitations(&self) -> Option<Vec<WorkspaceInvitationInput>> {
        let mut emails = parse_invite_emails(&self.addresses);
        if emails.is_empty()
            || emails.len() > 20
            || !emails.iter().all(|email| is_valid_email(email))
        {
            return None;
        }
        let mut seen = std::collections::HashSet::new();
        emails.retain(|email| seen.insert(email.to_lowercase()));
        Some(
            emails
                .into_iter()
                .map(|email| WorkspaceInvitationInput {
                    email,
                    role: self.role,
                    message: self.message.clone(),
                })
                .collect(),
        )
    }
}

#[derive(Debug, Clone)]
pub(super) enum PeopleDialog {
    Invite(InviteDraft),
    Remove(Member),
}

#[derive(Clone, Default)]
pub(super) struct PeopleState {
    pub dialog: Option<PeopleDialog>,
    pub busy: bool,
    pub status: Option<Result<String, String>>,
    pub invitations: Option<Arc<Vec<InviteResult>>>,
}

#[derive(Debug, Clone)]
pub(super) enum PeopleAction {
    RefreshDirectory,
    Open(PeopleDialog),
    Close,
    Run(PeopleOperation),
}

#[derive(Debug, Clone)]
pub(super) enum PeopleOperation {
    Invite(Vec<WorkspaceInvitationInput>),
    SetRole(String, Role),
    Remove(String),
}

pub(super) type InviteResult = (String, Result<WorkspaceInvitation, String>);

pub(super) enum PeopleOutcome {
    Invitations(Vec<InviteResult>),
    Role(Result<Member, String>),
    Removed(Result<String, String>),
}

impl PeopleOperation {
    pub fn execute(self, client: &mut Client<impl RequestTransport>) -> PeopleOutcome {
        match self {
            Self::Invite(inputs) => PeopleOutcome::Invitations(
                inputs
                    .into_iter()
                    .map(|input| {
                        let result = client
                            .invite_to_workspace(&input)
                            .map_err(|error| error.to_string());
                        (input.email, result)
                    })
                    .collect(),
            ),
            Self::SetRole(id, role) => PeopleOutcome::Role(
                client
                    .set_workspace_role(&id, role)
                    .map_err(|error| error.to_string()),
            ),
            Self::Remove(id) => PeopleOutcome::Removed(
                client
                    .remove_workspace_guest(&id)
                    .map(|()| id)
                    .map_err(|error| error.to_string()),
            ),
        }
    }
}

impl IonOfNotesApp {
    pub(super) fn roster_role(&self) -> Option<Role> {
        if !self.remote.is_remote() {
            return Some(Role::Owner);
        }
        let profile = self.account.view.profile.as_ref()?;
        self.sharing
            .members
            .iter()
            .find(|member| member.id == profile.user_id)
            .map(|member| member.role)
    }

    pub(super) fn apply_people_action(&mut self, action: PeopleAction) {
        let state = &mut self.settings.people;
        if state.busy {
            return;
        }
        match action {
            PeopleAction::RefreshDirectory => self.refresh_members(),
            PeopleAction::Open(dialog) => {
                state.status = None;
                state.invitations = None;
                state.dialog = Some(dialog);
            }
            PeopleAction::Close => *state = PeopleState::default(),
            PeopleAction::Run(operation) => {
                state.busy = true;
                state.status = None;
                if let Some(worker) = &self.remote.worker {
                    if !worker.send(RemoteCommand::People(operation)) {
                        state.busy = false;
                        state.status = Some(Err("The server is busy. Try again.".to_owned()));
                    }
                } else {
                    let outcome = operation.execute(self.session.client_mut());
                    self.finish_people_operation(outcome);
                }
            }
        }
    }

    pub(super) fn finish_people_operation(&mut self, outcome: PeopleOutcome) {
        let state = &mut self.settings.people;
        state.busy = false;
        let roster = Arc::make_mut(&mut self.sharing.members);
        match outcome {
            PeopleOutcome::Invitations(results) => {
                for (_, result) in &results {
                    if let Ok(invitation) = result {
                        upsert(roster, invitation.member.clone());
                    }
                }
                state.invitations = Some(Arc::new(results));
            }
            PeopleOutcome::Role(result) => {
                state.status = Some(result.map(|member| {
                    let status = format!("{} is now {}.", member.name, member.role.label());
                    upsert(roster, member);
                    status
                }));
            }
            PeopleOutcome::Removed(result) => {
                state.status = Some(result.map(|id| {
                    roster.retain(|member| member.id != id);
                    state.dialog = None;
                    "Guest removed.".to_owned()
                }));
            }
        }
    }
}

fn upsert(roster: &mut Vec<Member>, member: Member) {
    if let Some(entry) = roster.iter_mut().find(|entry| entry.id == member.id) {
        *entry = member;
    } else {
        roster.push(member);
    }
}
