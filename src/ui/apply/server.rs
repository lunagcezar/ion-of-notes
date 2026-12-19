//! Command family: server connection and login.

use std::sync::Arc;

use super::super::app::IonOfNotesApp;
use super::super::commands::ServerCommand;
use crate::app::desktop_session::{DesktopSession, DesktopStorageMode};
use crate::ui::server_status::ServerStatus;
use crate::ui::transition::ClientTransition;

impl IonOfNotesApp {
    fn remote_rest(&self) -> Option<crate::remote::RemoteRest> {
        match self.session.client().api() {
            crate::app::DesktopApi::Remote(remote) => Some(remote.rest()),
            crate::app::DesktopApi::Local(_) => None,
        }
    }

    fn remote_server_url(&self) -> Option<String> {
        self.remote_rest()
            .map(|_| self.server.url.trim_end_matches('/').to_string())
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
        if let Err(message) = crate::remote::validate_remote_url(&url) {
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
                let Some(url) = self.remote_server_url() else {
                    self.server.status = Some(ServerStatus::LoginFirst);
                    return;
                };
                if self.server.credentials.new_password != self.server.credentials.confirm_password
                {
                    self.server.status = Some(ServerStatus::PasswordsDiffer);
                    return;
                }
                let Some(rest) = self.remote_rest() else {
                    self.server.status = Some(ServerStatus::Disconnected);
                    return;
                };
                match rest.change_password(
                    &self.server.credentials.current_password,
                    &self.server.credentials.new_password,
                ) {
                    Ok(_) => {
                        let password = std::mem::take(&mut self.server.credentials.new_password);
                        self.server.credentials.current_password.clear();
                        self.server.credentials.confirm_password.clear();
                        self.start_server_connect(
                            url,
                            self.server.email.clone(),
                            Some(password),
                            None,
                            None,
                        );
                        if self.server.busy {
                            self.server.status = Some(ServerStatus::PasswordChanged);
                        }
                    }
                    Err(error) => self.server.status = Some(ServerStatus::RequestFailed(error)),
                }
            }
            ServerCommand::ResetServerPassword => {
                let Some(rest) = self.remote_rest() else {
                    self.server.status = Some(ServerStatus::Disconnected);
                    return;
                };
                match rest.reset_password(
                    &self.server.credentials.reset_email,
                    &self.server.credentials.reset_password,
                ) {
                    Ok(()) => {
                        self.server.credentials.reset_password.clear();
                        self.server.status = Some(ServerStatus::PasswordReset);
                    }
                    Err(error) => self.server.status = Some(ServerStatus::RequestFailed(error)),
                }
            }
            ServerCommand::ConnectServer => {
                if self.server.busy {
                    return;
                }
                let url = self.server.url.trim().trim_end_matches('/').to_string();
                let email = self.server.email.trim().to_string();
                let password = std::mem::take(&mut self.server.credentials.password);
                if url.is_empty() || email.is_empty() || password.is_empty() {
                    self.server.status = Some(ServerStatus::MissingCredentials);
                } else if self.server.register {
                    match crate::remote::register_account(
                        &url,
                        &email,
                        &password,
                        &std::mem::take(&mut self.server.credentials.invite_token),
                    ) {
                        Ok(_) => {
                            self.start_server_connect(url, email, Some(password), None, None);
                        }
                        Err(error) => self.server.status = Some(ServerStatus::RequestFailed(error)),
                    }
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
                match crate::remote::validate_remote_url(&url) {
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
        if let Some(remote) = self.remote_rest() {
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                if remote.log_out().is_err() {
                    let message = crate::i18n::ui_text("Could not revoke the remote session.");
                    ctx.data_mut(|data| {
                        data.insert_temp(egui::Id::unique("logout_notice"), message)
                    });
                    ctx.request_repaint();
                }
            });
        }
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
