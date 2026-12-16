//! Command family: server connection and login.

use std::sync::Arc;

use super::super::app::{NotionApp, ServerConnection};
use super::super::commands::Command;
use crate::i18n::ui_text;

impl NotionApp {
    fn remote_rest(&self) -> Option<crate::remote::RemoteRest> {
        match self.client.api() {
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
    ) {
        if self.server.busy {
            return;
        }
        if let Err(message) = crate::remote::validate_remote_url(&url) {
            self.server.status = Some(message);
            return;
        }
        self.server.busy = true;
        self.server.status = Some("Connecting...".to_string());
        let slot = Arc::clone(&self.server.slot);
        std::thread::spawn(move || {
            let result = (|| {
                let (token, remember) = match token {
                    Some(token) => (token, false),
                    None => {
                        let password = password.unwrap_or_default();
                        (crate::remote::login(&url, &email, &password)?.token, true)
                    }
                };
                let (client, workspace) = crate::app::build_remote_desktop(&url, &token)?;
                let remember = remember.then(|| crate::remote::RemoteSession {
                    base_url: url.clone(),
                    email,
                    token,
                });
                Ok(ServerConnection {
                    client,
                    workspace,
                    url,
                    remember,
                })
            })();
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(result);
            }
        });
    }

    /// Connect with an explicit bearer token without blocking startup.
    pub fn connect_server_with_token(&mut self, server: String, token: String) {
        self.server.url = server.clone();
        self.start_server_connect(server, self.server.email.clone(), None, Some(token));
    }

    /// Restore a remembered session for `server`, or open the login page when
    /// there is none. The actual connection stays off the UI thread.
    pub fn restore_server_session(&mut self, server: String) {
        self.server.url = server.clone();
        match crate::remote::read_session_at(&crate::remote::session_path(), &server) {
            Ok(Some(session)) => {
                self.server.email = session.email;
                self.start_server_connect(
                    server,
                    self.server.email.clone(),
                    None,
                    Some(session.token),
                );
            }
            Ok(None) => self.open_server_login(server),
            Err(error) => {
                self.open_server_login(server);
                self.server.status = Some(session_storage_error(
                    "Could not read the remembered session.",
                    error,
                ));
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
                self.replace_client(connection.client, connection.workspace);
                self.server.connected = true;
                self.server.status = Some(format!("Connected to {}", connection.url));
                if let Some(session) = connection.remember
                    && let Err(error) =
                        crate::remote::save_session_at(&crate::remote::session_path(), &session)
                {
                    self.server.status = Some(session_storage_error(
                        "Connected. Could not save the remembered session.",
                        error,
                    ));
                }
            }
            Err(error) => {
                self.server.status = Some(error);
                self.settings.open = true;
                self.settings.page = "Server".to_string();
            }
        }
    }

    pub(super) fn apply_server(&mut self, command: Command) {
        match command {
            Command::SetServerUrl(value) => {
                self.server.url = value;
                self.server.status = None;
            }
            Command::SetServerEmail(value) => {
                self.server.email = value;
                self.server.status = None;
            }
            Command::SetServerRegister(value) => {
                self.server.register = value;
                self.server.status = None;
            }
            Command::ChangeServerPassword => {
                let Some(url) = self.remote_server_url() else {
                    self.server.status = Some("Connect to a server first.".to_string());
                    return;
                };
                if self.server.credentials.new_password != self.server.credentials.confirm_password
                {
                    self.server.status = Some("The new passwords do not match.".to_string());
                    return;
                }
                let Some(rest) = self.remote_rest() else {
                    self.server.status = Some("Not connected to a server.".to_string());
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
                        self.server.status = Some("Password changed. Reconnecting...".to_string());
                        self.start_server_connect(
                            url,
                            self.server.email.clone(),
                            Some(password),
                            None,
                        );
                    }
                    Err(error) => self.server.status = Some(error),
                }
            }
            Command::ResetServerPassword => {
                let Some(rest) = self.remote_rest() else {
                    self.server.status = Some("Not connected to a server.".to_string());
                    return;
                };
                match rest.reset_password(
                    &self.server.credentials.reset_email,
                    &self.server.credentials.reset_password,
                ) {
                    Ok(()) => {
                        self.server.credentials.reset_password.clear();
                        self.server.status = Some("Member password reset.".to_string());
                    }
                    Err(error) => self.server.status = Some(error),
                }
            }
            Command::ConnectServer => {
                if self.server.busy {
                    return;
                }
                let url = self.server.url.trim().trim_end_matches('/').to_string();
                let email = self.server.email.trim().to_string();
                let password = std::mem::take(&mut self.server.credentials.password);
                if url.is_empty() || email.is_empty() || password.is_empty() {
                    self.server.status =
                        Some("Server, email and password are required.".to_string());
                } else if self.server.register {
                    match crate::remote::register_account(
                        &url,
                        &email,
                        &password,
                        &std::mem::take(&mut self.server.credentials.invite_token),
                    ) {
                        Ok(_) => {
                            self.start_server_connect(url, email, Some(password), None);
                        }
                        Err(error) => self.server.status = Some(error),
                    }
                } else {
                    self.start_server_connect(url, email, Some(password), None);
                }
            }
            Command::DisconnectServer => {
                let session_error = crate::remote::clear_session().err();
                let (client, workspace, catalog) = crate::app::build_desktop_catalog()
                    .unwrap_or_else(|error| {
                        eprintln!("could not reload the workspace ({error}); staying in memory");
                        crate::app::fallback_desktop()
                    });
                self.catalog = catalog;
                self.catalog_path = Some(crate::store::catalog_path());
                self.replace_client(client, workspace);
                self.server.busy = false;
                self.server.connected = false;
                self.server.credentials.password.clear();
                self.server.status = Some(match session_error {
                    Some(error) => {
                        self.settings.open = true;
                        self.settings.page = "Server".into();
                        session_storage_error(
                            "Using the local workspace. Could not remove the remembered session.",
                            error,
                        )
                    }
                    None => ui_text("Using the local workspace."),
                });
            }
            other => debug_assert!(false, "unexpected server command: {other:?}"),
        }
    }
}

fn session_storage_error(message: &str, error: std::io::Error) -> String {
    format!("{} ({error})", ui_text(message))
}
