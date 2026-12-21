//! Command family: server connection and login.

use std::sync::Arc;

use super::super::account_job::{AccountJob, AccountJobPurpose};
use super::super::app::IonOfNotesApp;
use super::super::commands::ServerCommand;
use crate::app::desktop_session::{DesktopSession, DesktopStorageMode};
use crate::app::{RemoteAccountOperation, RemoteAccountOutcome, spawn_remote_registration};
use crate::ui::server_status::ServerStatus;
use crate::ui::transition::ClientTransition;

impl IonOfNotesApp {
    fn remote_server_url(&self) -> Option<String> {
        self.session
            .client()
            .api()
            .is_remote()
            .then(|| self.server.url.trim_end_matches('/').to_string())
    }
    /// Start a background login/connect. The UI keeps rendering while the
    /// network call runs; `poll_server` applies the result on a later frame.
    fn start_server_connect(
        &mut self,
        url: String,
        email: String,
        password: Option<String>,
        token: Option<String>,
        remembered_warning: Option<std::io::Error>,
    ) {
        if self.server.busy {
            return;
        }
        if let Err(message) = crate::app::validate_server_url(&url) {
            self.server.status = Some(ServerStatus::InvalidEndpoint(message));
            return;
        }
        self.server.busy = true;
        self.server.status = Some(ServerStatus::Connecting);
        let slot = Arc::clone(&self.server.slot);
        std::thread::spawn(move || {
            let result = DesktopSession::connect(url, email, password, token, remembered_warning);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(result);
            }
        });
    }

    pub(in crate::ui) fn invalidate_connection_request(&mut self) {
        self.server.slot = Default::default();
        self.server.account_job = None;
        self.server.busy = false;
    }

    /// Connect with an explicit bearer token without blocking startup.
    pub fn connect_server_with_token(&mut self, server: String, token: String) {
        self.invalidate_connection_request();
        self.server.url = server.clone();
        self.start_server_connect(server, self.server.email.clone(), None, Some(token), None);
    }

    /// Restore a remembered session for `server`, or open the login page when
    /// there is none. The actual connection stays off the UI thread.
    pub fn restore_server_session(&mut self, server: String) {
        self.invalidate_connection_request();
        self.server.url = server.clone();
        match self.desktop_session.read_remembered(&server) {
            Ok(Some(session)) => {
                self.server.email = session.email;
                self.start_server_connect(
                    server,
                    self.server.email.clone(),
                    None,
                    Some(session.token),
                    None,
                );
            }
            Ok(None) => self.open_server_login(server),
            Err(error) => {
                self.open_server_login(server);
                self.server.status = Some(ServerStatus::ReadRemembered(error.to_string()));
            }
        }
    }

    pub fn resume_saved_server(&mut self) {
        match self.desktop_session.startup_session() {
            Ok(Some(remembered)) => {
                let session = remembered.session;
                self.server.url = session.base_url;
                self.server.email = session.email;
                self.start_server_connect(
                    self.server.url.clone(),
                    self.server.email.clone(),
                    None,
                    Some(session.token),
                    remembered.migration.into_error(),
                );
                if !self.server.busy {
                    self.settings.open = true;
                    self.settings.page = "Server".into();
                }
            }
            Ok(None) => {}
            Err(error) => {
                self.open_server_login(self.server.url.clone());
                self.server.status = Some(ServerStatus::ReadRemembered(error.to_string()));
            }
        }
    }

    /// Apply a finished background connection.
    pub(crate) fn poll_server(&mut self) {
        self.poll_account_job();
        if !self.server.busy {
            return;
        }
        let done = self
            .server
            .slot
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        let Some(result) = done else {
            return;
        };
        self.server.busy = false;
        match result {
            Ok(connection) => {
                if self.has_unexported_temporary_edits() {
                    self.recovery_message = Some(crate::i18n::ui_text(
                        "Export your temporary changes before retrying storage or connecting.",
                    ));
                    return;
                }
                self.begin_client_transition(ClientTransition::Connect(Box::new(connection)));
            }
            Err(error) => {
                self.server.status = Some(ServerStatus::RequestFailed(error));
                if !self.first_run_setup {
                    self.settings.open = true;
                    self.settings.page = "Server".to_string();
                }
            }
        }
    }

    pub(super) fn apply_server(&mut self, command: ServerCommand) {
        match command {
            ServerCommand::SetServerUrl(value) => {
                if self.server.url != value {
                    self.invalidate_connection_request();
                }
                self.server.url = value;
                self.server.status = None;
            }
            ServerCommand::SetServerEmail(value) => {
                self.server.email = value;
                self.server.status = None;
            }
            ServerCommand::SetServerRegister(value) => {
                self.server.register = value;
                self.server.status = None;
            }
            ServerCommand::ChangeServerPassword => {
                let current = std::mem::take(&mut self.server.credentials.current_password);
                let new = self.server.credentials.new_password.clone();
                let confirm = self.server.credentials.confirm_password.clone();
                let _ = self.request_password_change(&current, &new, &confirm);
            }
            ServerCommand::ResetServerPassword => {
                let email = self.server.credentials.reset_email.clone();
                let password = self.server.credentials.reset_password.clone();
                let _ = self.request_password_reset(&email, &password);
            }
            ServerCommand::ConnectServer => {
                if self.server.busy || self.server.account_job.is_some() {
                    return;
                }
                let url = self.server.url.trim().trim_end_matches('/').to_string();
                let email = self.server.email.trim().to_string();
                let password = std::mem::take(&mut self.server.credentials.password);
                if url.is_empty() || email.is_empty() || password.is_empty() {
                    self.server.status = Some(ServerStatus::MissingCredentials);
                } else if self.server.register {
                    let invite = std::mem::take(&mut self.server.credentials.invite_token);
                    let _ = self.request_registration(&url, &email, &password, &invite);
                } else {
                    self.start_server_connect(url, email, Some(password), None, None);
                }
            }
            ServerCommand::DisconnectServer => self.request_server_disconnect(),
            ServerCommand::LogOut => {
                self.invalidate_connection_request();
                self.begin_client_transition(ClientTransition::LogOut);
            }
            ServerCommand::ConfirmServerAddress => {
                use crate::ui::commands::SignInStep;
                let url = self.server.url.trim().trim_end_matches('/').to_string();
                match crate::app::validate_server_url(&url) {
                    Ok(()) => {
                        self.server.url = url;
                        self.server.status = None;
                        self.sign_in_step = SignInStep::Credentials;
                    }
                    Err(message) => {
                        self.server.status = Some(ServerStatus::InvalidEndpoint(message));
                    }
                }
            }
            ServerCommand::BackToSignInChoice => {
                self.server.status = None;
                self.sign_in_step = crate::ui::commands::SignInStep::Choice;
            }
            ServerCommand::BackToServerAddress => {
                self.server.status = None;
                self.sign_in_step = crate::ui::commands::SignInStep::Server;
            }
        }
    }

    /// True while a server connect/account job or its departure transition is in flight.
    pub fn has_pending_server_operation(&self) -> bool {
        self.server.busy || self.server.account_job.is_some() || self.shutdown.is_active()
    }

    /// Update the editable server password-change draft without submitting it.
    pub fn set_password_change_draft(
        &mut self,
        current_password: &str,
        new_password: &str,
        confirm_password: &str,
    ) {
        self.server.credentials.current_password = current_password.to_string();
        self.server.credentials.new_password = new_password.to_string();
        self.server.credentials.confirm_password = confirm_password.to_string();
    }

    /// Current editable server password-change draft after completion policy.
    pub fn password_change_draft(&self) -> (String, String, String) {
        (
            self.server.credentials.current_password.clone(),
            self.server.credentials.new_password.clone(),
            self.server.credentials.confirm_password.clone(),
        )
    }

    /// Start a background password change; duplicate jobs are rejected.
    pub fn request_password_change(
        &mut self,
        current_password: &str,
        new_password: &str,
        confirm_password: &str,
    ) -> bool {
        if self.account_job_blocked() {
            return false;
        }
        let Some(url) = self.remote_server_url() else {
            self.server.status = Some(ServerStatus::LoginFirst);
            return false;
        };
        if new_password != confirm_password {
            self.server.status = Some(ServerStatus::PasswordsDiffer);
            return false;
        }
        let operation = RemoteAccountOperation::ChangePassword {
            current_password: current_password.to_string(),
            new_password: new_password.to_string(),
        };
        match self
            .session
            .client()
            .api()
            .spawn_remote_account_job(operation)
        {
            Ok(Some(receiver)) => {
                self.server.account_job = Some(AccountJob {
                    session: self.collaboration.session.clone(),
                    purpose: AccountJobPurpose::ChangePassword {
                        url,
                        email: self.server.email.clone(),
                        new_password: new_password.to_string(),
                    },
                    receiver,
                });
                self.server.status = None;
                true
            }
            Ok(None) => {
                self.server.status = Some(ServerStatus::Disconnected);
                false
            }
            Err(error) => {
                self.server.status = Some(ServerStatus::RequestFailed(error.to_string()));
                false
            }
        }
    }

    /// Start a background member password reset; duplicate jobs are rejected.
    pub fn request_password_reset(&mut self, email: &str, new_password: &str) -> bool {
        if self.account_job_blocked() {
            return false;
        }
        let operation = RemoteAccountOperation::ResetPassword {
            email: email.to_string(),
            new_password: new_password.to_string(),
        };
        match self
            .session
            .client()
            .api()
            .spawn_remote_account_job(operation)
        {
            Ok(Some(receiver)) => {
                self.server.account_job = Some(AccountJob {
                    session: self.collaboration.session.clone(),
                    purpose: AccountJobPurpose::ResetPassword,
                    receiver,
                });
                self.server.status = None;
                true
            }
            Ok(None) => {
                self.server.status = Some(ServerStatus::Disconnected);
                false
            }
            Err(error) => {
                self.server.status = Some(ServerStatus::RequestFailed(error.to_string()));
                false
            }
        }
    }

    /// Start invited registration on a background job; duplicate jobs are
    /// rejected and the result is applied only to the originating session.
    pub fn request_registration(
        &mut self,
        url: &str,
        email: &str,
        password: &str,
        invite_token: &str,
    ) -> bool {
        if self.account_job_blocked() {
            return false;
        }
        match spawn_remote_registration(
            url.to_string(),
            email.to_string(),
            password.to_string(),
            invite_token.to_string(),
        ) {
            Ok(receiver) => {
                self.server.account_job = Some(AccountJob {
                    session: self.collaboration.session.clone(),
                    purpose: AccountJobPurpose::Register {
                        url: url.to_string(),
                        email: email.to_string(),
                        password: password.to_string(),
                    },
                    receiver,
                });
                self.server.status = Some(ServerStatus::Connecting);
                true
            }
            Err(error) => {
                self.server.status = Some(ServerStatus::RequestFailed(error.to_string()));
                false
            }
        }
    }

    fn account_job_blocked(&self) -> bool {
        self.server.busy || self.server.account_job.is_some()
    }

    pub(in crate::ui) fn poll_account_job(&mut self) {
        let Some(job) = &self.server.account_job else {
            return;
        };
        let outcome = match job.receiver.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        };
        let job = self.server.account_job.take().expect("checked account job");
        if job.session != self.collaboration.session {
            return;
        }
        let Some(outcome) = outcome else {
            self.clear_account_job_drafts(&job.purpose);
            self.server.status = Some(ServerStatus::RequestFailed(crate::i18n::ui_text(
                "The account operation worker stopped.",
            )));
            return;
        };
        self.finish_account_job(job.purpose, outcome);
    }

    fn clear_account_job_drafts(&mut self, purpose: &AccountJobPurpose) {
        match purpose {
            AccountJobPurpose::ChangePassword { .. } => {
                self.server.credentials.current_password.clear();
                self.server.credentials.new_password.clear();
                self.server.credentials.confirm_password.clear();
            }
            AccountJobPurpose::ResetPassword => {
                self.server.credentials.reset_password.clear();
            }
            AccountJobPurpose::Register { .. } => {
                self.server.credentials.password.clear();
                self.server.credentials.invite_token.clear();
            }
        }
    }

    fn finish_account_job(&mut self, purpose: AccountJobPurpose, outcome: RemoteAccountOutcome) {
        self.clear_account_job_drafts(&purpose);
        match (purpose, outcome) {
            (
                AccountJobPurpose::ChangePassword {
                    url,
                    email,
                    new_password,
                },
                RemoteAccountOutcome::PasswordChanged(Ok(_)),
            ) => {
                self.start_server_connect(url, email, Some(new_password), None, None);
                if self.server.busy {
                    self.server.status = Some(ServerStatus::PasswordChanged);
                }
            }
            (
                AccountJobPurpose::ChangePassword { .. },
                RemoteAccountOutcome::PasswordChanged(Err(error)),
            ) => {
                self.server.status = Some(ServerStatus::RequestFailed(error));
            }
            (AccountJobPurpose::ResetPassword, RemoteAccountOutcome::PasswordReset(Ok(()))) => {
                self.server.status = Some(ServerStatus::PasswordReset);
            }
            (AccountJobPurpose::ResetPassword, RemoteAccountOutcome::PasswordReset(Err(error))) => {
                self.server.status = Some(ServerStatus::RequestFailed(error));
            }
            (
                AccountJobPurpose::Register {
                    url,
                    email,
                    password,
                },
                RemoteAccountOutcome::Registered(Ok(_)),
            ) => {
                self.start_server_connect(url, email, Some(password), None, None);
            }
            (AccountJobPurpose::Register { .. }, RemoteAccountOutcome::Registered(Err(error))) => {
                self.server.status = Some(ServerStatus::RequestFailed(error));
            }
            _ => {}
        }
    }

    /// Disconnect after confirming all work owned by the departing client.
    pub fn request_server_disconnect(&mut self) {
        self.invalidate_connection_request();
        self.begin_client_transition(ClientTransition::Disconnect);
    }

    pub(in crate::ui) fn finish_client_transition(
        &mut self,
        transition: ClientTransition,
        ctx: &egui::Context,
    ) {
        match transition {
            ClientTransition::Connect(connection) => {
                let remembered = self
                    .desktop_session
                    .remember(&connection)
                    .err()
                    .or(connection.remembered_warning);
                self.replace_client(
                    connection.client,
                    connection.workspace,
                    DesktopStorageMode::Remote,
                );
                self.server.connected = true;
                self.first_run_setup = false;
                self.sign_in_step = crate::ui::commands::SignInStep::Choice;
                self.server.status = Some(ServerStatus::Connected(connection.url));
                if let Some(error) = remembered {
                    self.server.status = Some(ServerStatus::SaveRemembered(error.to_string()));
                    self.settings.open = true;
                    self.settings.page = "Server".into();
                }
            }
            ClientTransition::Disconnect => self.install_disconnected_session(),
            ClientTransition::LogOut => self.return_to_sign_in(ctx),
        }
    }

    fn return_to_sign_in(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        self.session
            .client()
            .api()
            .spawn_remote_logout(move |_error| {
                let message = crate::i18n::ui_text("Could not revoke the remote session.");
                ctx.data_mut(|data| data.insert_temp(egui::Id::unique("logout_notice"), message));
                ctx.request_repaint();
            });
        let remembered = self.desktop_session.forget();
        let (client, workspace, _) = crate::app::fallback_desktop();
        self.replace_client(
            client,
            workspace,
            DesktopStorageMode::Temporary {
                reason: crate::i18n::ui_text("Signed out"),
            },
        );
        self.server.connected = false;
        self.server.register = false;
        self.server.credentials = Default::default();
        self.server.status = None;
        self.settings.open = false;
        self.first_run_setup = true;
        self.sign_in_step = crate::ui::commands::SignInStep::Choice;
        if let Err(error) = remembered {
            self.server.status = Some(ServerStatus::RemoveRemembered(error.to_string()));
        }
    }

    pub(in crate::ui) fn cancel_client_transition_status(&mut self) {
        self.server.status = Some(ServerStatus::RequestFailed(crate::i18n::ui_text(
            "Connection change canceled. Your current workspace is still open.",
        )));
    }

    pub(super) fn install_disconnected_session(&mut self) {
        let session_error = self.desktop_session.forget().err();
        let local = self.desktop_session.open_local();
        self.install_local_session(local);
        self.server.busy = false;
        self.server.connected = false;
        self.server.credentials.password.clear();
        self.server.status = Some(match session_error {
            Some(error) => {
                self.settings.open = true;
                self.settings.page = "Server".into();
                ServerStatus::RemoveRemembered(error.to_string())
            }
            None => ServerStatus::LocalWorkspace,
        });
    }
}
