//! Commands owned by server.

#[derive(Debug, Clone)]
pub(in crate::ui) enum ServerCommand {
    SetServerUrl(String),
    SetServerEmail(String),
    SetServerRegister(bool),
    ChangeServerPassword,
    ResetServerPassword,
    ConnectServer,
    DisconnectServer,
    LogOut,
    ConfirmServerAddress,
    BackToSignInChoice,
    BackToServerAddress,
}
