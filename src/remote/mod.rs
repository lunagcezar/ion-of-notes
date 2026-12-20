//! Remote `WorkspaceApi` adapter: blocking REST + background WebSocket (spec-044).
//!
//! REST calls use ureq so the egui thread stays synchronous. A background
//! thread owns the WebSocket, reconnects with `?since=` and forwards typed
//! `ServerMessage`s to the UI through a Tokio broadcast channel.

use crate::auth::{LoginInput, SessionResponse};
use crate::client::{Client, ClientError, MediaTransport, v2_response_error};
use crate::model::Workspace;
use crate::server::realtime::{Awareness, ClientMessage, ServerMessage};
use crate::server::{
    API_VERSION, AUTH_HEADER, ApiRequest, ApiResponse, CollabTransport, CrdtSyncInput,
    CrdtSyncOutput, CrdtUpdateInput, CrdtUpdateOutput, Envelope, Method, RequestTransport,
    VERSION_HEADER, url_encode,
};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use futures_util::{SinkExt, StreamExt};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc};
use tokio_tungstenite::tungstenite::Message;

enum WsCommand {
    /// Wake the socket loop to flush the latest pending awareness.
    Awareness,
}

mod awareness;
mod crdt;
mod http;
mod realtime;
mod session;
#[cfg(any(feature = "desktop", feature = "android"))]
pub(crate) use session::read_saved_session_at;
#[cfg(windows)]
pub(crate) mod windows_acl;

pub use awareness::PendingAwareness;
use http::{agent, execute, get_json};
use realtime::spawn_ws;
pub use session::{
    CredentialMigration, RememberedSession, RemoteSession, clear_session, clear_session_at,
    clear_session_with_store, load_any_session_with_store, load_remembered_session, load_session,
    load_session_at, load_session_with_store, load_session_with_store_checked, read_session_at,
    save_session, save_session_at, save_session_with_store, session_path,
};

/// Reject plaintext remote transports outside loopback (spec-155).
pub fn validate_remote_url(base_url: &str) -> Result<(), String> {
    let base = base_url.trim().trim_end_matches('/');
    let Some((scheme, rest)) = base.split_once("://") else {
        return Err("server URL must include http(s):// or ws(s)://".to_string());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split_once(']').map(|(host, _)| host).unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let loopback = host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "::1"
        || host == "0.0.0.0";
    match scheme.to_ascii_lowercase().as_str() {
        "https" | "wss" => Ok(()),
        "http" | "ws" if loopback => Ok(()),
        "http" | "ws" => Err(
            "plaintext server URLs are only allowed for loopback; use https:// or wss://"
                .to_string(),
        ),
        other => Err(format!("unsupported server scheme: {other}")),
    }
}

/// Log in to a remote server and return the session token.
pub fn login(base_url: &str, email: &str, password: &str) -> Result<SessionResponse, String> {
    validate_remote_url(base_url)?;
    let base = base_url.trim_end_matches('/');
    let body = serde_json::to_string(&LoginInput {
        email: email.to_string(),
        password: password.to_string(),
    })
    .map_err(|error| error.to_string())?;
    let mut response = agent()
        .post(format!("{base}/api/v2/auth/login"))
        .header(VERSION_HEADER, API_VERSION)
        .header("Content-Type", "application/json")
        .send(&body)
        .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&status) {
        return Err(text);
    }
    let envelope: Envelope<SessionResponse> =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    envelope.data.ok_or_else(|| {
        envelope
            .error
            .unwrap_or_else(|| "empty response".to_string())
    })
}

/// Register an invited member and return its session (spec-152).
pub fn register_account(
    base_url: &str,
    email: &str,
    password: &str,
    invite_token: &str,
) -> Result<SessionResponse, String> {
    validate_remote_url(base_url)?;
    let base = base_url.trim_end_matches('/');
    let body = serde_json::json!({
        "email": email,
        "password": password,
        "invite_token": invite_token,
    })
    .to_string();
    let mut response = agent()
        .post(format!("{base}/api/v2/auth/register"))
        .header(VERSION_HEADER, API_VERSION)
        .header("Content-Type", "application/json")
        .send(&body)
        .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&status) {
        return Err(text);
    }
    let envelope: Envelope<SessionResponse> =
        serde_json::from_str(&text).map_err(|error| error.to_string())?;
    envelope.data.ok_or_else(|| {
        envelope
            .error
            .unwrap_or_else(|| "empty response".to_string())
    })
}

/// REST-only remote transport, safe to move into a background worker.
///
/// It deliberately has no real-time state: the UI keeps the WebSocket in
/// [`RemoteApi`], while blocking REST/CRDT calls run on the worker thread
/// (spec-108).
#[derive(Clone)]
pub struct RemoteRest {
    base: String,
    token: String,
    agent: ureq::Agent,
}

impl RemoteRest {
    /// Build a REST client for an existing base URL and token.
    pub fn connect(base: &str, token: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
            token: token.to_string(),
            agent: agent(),
        }
    }

    /// The bearer token this client sends.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Download one validated video blob with the bearer session (spec-352).
    pub fn download_media_blob(&self, id: &str) -> Result<Vec<u8>, String> {
        Client::new(self.clone())
            .download_video(id)
            .map_err(|error| error.to_string())
    }

    /// Revoke the current session on the server.
    pub fn log_out(&self) -> Result<(), String> {
        let _: String = self.post_json("/api/v2/auth/logout", &())?;
        Ok(())
    }

    /// Change the caller's password and return a fresh session.
    pub fn change_password(
        &self,
        current_password: &str,
        new_password: &str,
    ) -> Result<SessionResponse, String> {
        self.post_json(
            "/api/v2/auth/password",
            &serde_json::json!({
                "current_password": current_password,
                "new_password": new_password,
            }),
        )
    }

    /// Reset another member's password (owner only).
    pub fn reset_password(&self, email: &str, new_password: &str) -> Result<(), String> {
        let _: serde_json::Value = self.post_json(
            "/api/v2/auth/reset",
            &serde_json::json!({ "email": email, "new_password": new_password }),
        )?;
        Ok(())
    }

    fn post_json<T: Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        value: &T,
    ) -> Result<R, String> {
        let body = serde_json::to_string(value).map_err(|error| error.to_string())?;
        let mut response = self
            .agent
            .post(format!("{}{}", self.base, path))
            .header(VERSION_HEADER, API_VERSION)
            .header(AUTH_HEADER, format!("Bearer {}", self.token))
            .header("Content-Type", "application/json")
            .send(&body)
            .map_err(|error| error.to_string())?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|error| error.to_string())?;
        if !(200..300).contains(&status) {
            return Err(text);
        }
        let envelope: Envelope<R> =
            serde_json::from_str(&text).map_err(|error| error.to_string())?;
        envelope.data.ok_or_else(|| {
            envelope
                .error
                .unwrap_or_else(|| "empty response".to_string())
        })
    }
}

impl MediaTransport for RemoteRest {
    fn download_video_content(
        &self,
        id: &str,
        bearer: Option<&str>,
    ) -> Result<Vec<u8>, ClientError> {
        if !crate::media::valid_video_blob_id(id) {
            return Err(ClientError::NotFound(id.to_owned()));
        }
        let bearer = bearer.unwrap_or(&self.token);
        let mut response = self
            .agent
            .get(format!(
                "{}/api/v2/media/blob/{}",
                self.base,
                url_encode(id)
            ))
            .header(VERSION_HEADER, API_VERSION)
            .header(AUTH_HEADER, format!("Bearer {bearer}"))
            .call()
            .map_err(|error| ClientError::Http(503, error.to_string()))?;
        let status = response.status().as_u16();
        if status == 404 {
            return Err(ClientError::NotFound(id.to_owned()));
        }
        if !(200..300).contains(&status) {
            let body = response
                .body_mut()
                .with_config()
                .limit(64 * 1024)
                .read_to_string()
                .unwrap_or_else(|error| format!("could not read server error: {error}"));
            return Err(v2_response_error(status, body));
        }
        let mime = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .map(str::trim);
        if status != 200
            || !mime.is_some_and(|mime| {
                mime.eq_ignore_ascii_case(crate::media::MP4_MIME)
                    || mime.eq_ignore_ascii_case(crate::media::WEBM_MIME)
            })
        {
            return Err(ClientError::Decode(
                "server did not return a complete MP4 or WebM response".into(),
            ));
        }
        response
            .body_mut()
            .with_config()
            .limit(crate::media::MAX_VIDEO_BYTES as u64)
            .read_to_vec()
            .map_err(|error| ClientError::Decode(error.to_string()))
    }
}

impl RequestTransport for RemoteRest {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
        let url = format!("{}{}", self.base, request.path);
        match execute(
            &self.agent,
            request.method,
            &url,
            &request.headers,
            request.body.as_deref(),
            request.body_bytes.as_deref(),
        ) {
            Ok((status, request_id, body)) => ApiResponse {
                status,
                body,
                request_id,
            },
            Err(error) => ApiResponse {
                status: 503,
                body: serde_json::to_string(&Envelope::<()>::err(error)).unwrap_or_default(),
                request_id: None,
            },
        }
    }
}

/// Remote transport used by the desktop when `--server` is set.
#[derive(Clone)]
pub struct RemoteApi {
    rest: RemoteRest,
    realtime_rx: Arc<Mutex<Option<broadcast::Receiver<ServerMessage>>>>,
    ws_tx: mpsc::Sender<WsCommand>,
    /// Latest cursor that could not be handed to the socket yet. Bounded to one
    /// entry; reconnecting flushes it.
    pending_awareness: Arc<PendingAwareness>,
}

impl RemoteApi {
    /// Connect the REST client and start the background WebSocket.
    pub fn connect(base: &str, token: &str) -> Result<Self, String> {
        let rest = RemoteRest::connect(base, token);
        let workspace: Workspace =
            get_json(&rest.agent, &format!("{}/api/workspace", rest.base), None)?;
        let workspace_id = workspace.settings.id;
        let (realtime_tx, realtime_rx) = broadcast::channel(256);
        let (ws_tx, ws_rx) = mpsc::channel(64);
        let pending_awareness = Arc::new(PendingAwareness::new());
        spawn_ws(
            rest.base.clone(),
            rest.token.clone(),
            workspace_id,
            realtime_tx.clone(),
            ws_rx,
            Arc::clone(&pending_awareness),
        );
        Ok(Self {
            rest,
            realtime_rx: Arc::new(Mutex::new(Some(realtime_rx))),
            ws_tx,
            pending_awareness,
        })
    }

    /// A REST-only clone for the background request worker.
    pub fn rest(&self) -> RemoteRest {
        self.rest.clone()
    }

    /// Download one validated video blob through the authenticated REST client.
    pub fn download_media_blob(&self, id: &str) -> Result<Vec<u8>, String> {
        self.rest.download_media_blob(id)
    }
}

impl RequestTransport for RemoteApi {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
        self.rest.handle(request)
    }
}

impl MediaTransport for RemoteApi {
    fn download_video_content(
        &self,
        id: &str,
        bearer: Option<&str>,
    ) -> Result<Vec<u8>, ClientError> {
        self.rest.download_video_content(id, bearer)
    }
}
