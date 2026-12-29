//! Locally generated connection messages translated when the view is built.

use crate::i18n::{t, t_arg};

pub(super) enum ServerStatus {
    LoginRequired,
    LoginFirst,
    MissingCredentials,
    Connecting,
    Connected(String),
    ConnectedFailover { endpoint: String, count: usize },
    Disconnected,
    InvalidEndpoint(String),
    RequestFailed(String),
    PasswordsDiffer,
    PasswordChanged,
    PasswordReset,
    ReadRemembered(String),
    SaveRemembered(String),
    RemoveRemembered(String),
    LocalWorkspace,
    AccountDeleted,
}

impl ServerStatus {
    pub(super) fn label(&self) -> String {
        match self {
            Self::LoginRequired => t("server_status_login_required"),
            Self::LoginFirst => t("server_status_login_first"),
            Self::MissingCredentials => t("server_status_missing_credentials"),
            Self::Connecting => t("server_status_connecting"),
            Self::Connected(endpoint) => t_arg("server_status_connected_to", "endpoint", endpoint),
            Self::ConnectedFailover { endpoint, count } => {
                t_arg("server_status_connected_failover", "endpoint", endpoint)
                    .replace("%{count}", &count.to_string())
            }
            Self::Disconnected => t("server_status_disconnected"),
            Self::InvalidEndpoint(detail) => {
                t_arg("server_status_invalid_endpoint", "detail", detail)
            }
            Self::RequestFailed(detail) => t_arg("server_status_request_failed", "detail", detail),
            Self::PasswordsDiffer => t("server_status_passwords_differ"),
            Self::PasswordChanged => t("server_status_password_changed"),
            Self::PasswordReset => t("server_status_password_reset"),
            Self::ReadRemembered(detail) => {
                t_arg("server_status_read_remembered", "detail", detail)
            }
            Self::SaveRemembered(detail) => {
                t_arg("server_status_save_remembered", "detail", detail)
            }
            Self::RemoveRemembered(detail) => {
                t_arg("server_status_remove_remembered", "detail", detail)
            }
            Self::LocalWorkspace => t("server_status_local_workspace"),
            Self::AccountDeleted => t("server_status_account_deleted"),
        }
    }
}
