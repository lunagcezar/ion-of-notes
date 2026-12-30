//! Remote `WorkspaceApi` adapter: blocking REST + background WebSocket (spec-044).
//!
//! REST calls use ureq so the egui thread stays synchronous. A background
//! thread owns the WebSocket, reconnects with `?since=` and forwards typed
//! `ServerMessage`s to the UI through a Tokio broadcast channel.

use crate::auth::{LoginInput, SessionResponse};
use crate::client::{Client, ClientError, MediaTransport, v2_response_error};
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
use http::{agent, execute};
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

/// Parse one or more server endpoints separated by commas, semicolons or
/// newlines. Order is priority order; duplicates are removed (spec 0674).
pub fn parse_server_endpoints(input: &str) -> Result<Vec<String>, String> {
    let mut endpoints = Vec::new();
    for raw in input.split([',', ';', '\n', '\r']) {
        let endpoint = raw.trim().trim_end_matches('/');
        if endpoint.is_empty() {
            continue;
        }
        validate_remote_url(endpoint)?;
        if !endpoints.iter().any(|known| known == endpoint) {
            endpoints.push(endpoint.to_string());
        }
    }
    if endpoints.is_empty() {
        return Err("enter at least one server URL".to_string());
    }
    Ok(endpoints)
}

/// Attempt login against each endpoint in order and report the active one.
pub fn login_endpoints(
    endpoints: &[String],
    email: &str,
    password: &str,
) -> Result<(SessionResponse, String), String> {
    if endpoints.is_empty() {
        return Err("enter at least one server URL".to_string());
    }
    let mut failures = Vec::new();
    for endpoint in endpoints {
        let normalized = endpoint.trim().trim_end_matches('/');
        validate_remote_url(normalized)?;
        match login(normalized, email, password) {
            Ok(session) => return Ok((session, normalized.to_string())),
            Err(error) => failures.push(format!("{normalized}: {error}")),
        }
    }
    Err(failures.join("; "))
}

/// Shared ordered endpoint pool used by REST, media and WebSocket transports.
/// Clones share the active index so a failover discovered by one request is
/// reused by later requests and the WebSocket reconnect loop (spec 0674).
#[derive(Clone)]
pub(crate) struct EndpointPool {
    urls: Arc<Vec<String>>,
    active: Arc<Mutex<usize>>,
}

impl EndpointPool {
    fn new(urls: Vec<String>) -> Self {
        Self {
            urls: Arc::new(urls),
            active: Arc::new(Mutex::new(0)),
        }
    }

    fn active_index(&self) -> usize {
        let current = self.active.lock().map(|guard| *guard).unwrap_or(0);
        current.min(self.urls.len().saturating_sub(1))
    }

    fn active_url(&self) -> String {
        self.urls
            .get(self.active_index())
            .cloned()
            .unwrap_or_default()
    }

    fn mark_active(&self, index: usize) {
        if index < self.urls.len()
            && let Ok(mut active) = self.active.lock()
        {
            *active = index;
        }
    }

    fn candidates(&self) -> Vec<(usize, String)> {
        let len = self.urls.len();
        if len == 0 {
            return Vec::new();
        }
        let start = self.active_index();
        (0..len)
            .map(|offset| {
                let index = (start + offset) % len;
                (index, self.urls[index].clone())
            })
            .collect()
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
    pool: EndpointPool,
    token: String,
    agent: ureq::Agent,
}

impl RemoteRest {
    /// Build a REST client for an existing base URL and token.
    pub fn connect(base: &str, token: &str) -> Self {
        Self::connect_endpoints(&[base.to_string()], token)
    }

    /// Build a REST client with ordered failover endpoints (spec 0674).
    pub fn connect_endpoints(endpoints: &[String], token: &str) -> Self {
        let urls = endpoints
            .iter()
            .map(|endpoint| endpoint.trim().trim_end_matches('/').to_string())
            .filter(|endpoint| !endpoint.is_empty())
            .collect();
        Self {
            pool: EndpointPool::new(urls),
            token: token.to_string(),
            agent: agent(),
        }
    }

    /// The currently active endpoint after any failover.
    pub fn base_url(&self) -> String {
        self.pool.active_url()
    }

    pub(super) fn pool(&self) -> EndpointPool {
        self.pool.clone()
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

    fn execute_with_failover(
        &self,
        method: Method,
        path: &str,
        headers: &BTreeMap<String, String>,
        body: Option<&str>,
        body_bytes: Option<&[u8]>,
    ) -> Result<(u16, Option<String>, String), String> {
        let candidates = self.pool.candidates();
        let count = candidates.len();
        let retryable = matches!(method, Method::Get)
            || headers
                .keys()
                .any(|name| name.eq_ignore_ascii_case("idempotency-key"));
        let mut last_error = None;
        let mut last_response = None;
        for (position, (index, base)) in candidates.into_iter().enumerate() {
            let url = format!("{base}{path}");
            match execute(&self.agent, method, &url, headers, body, body_bytes) {
                Ok((status, request_id, text)) => {
                    if retryable && matches!(status, 502..=504) && position + 1 < count {
                        last_response = Some((status, request_id, text));
                        continue;
                    }
                    self.pool.mark_active(index);
                    return Ok((status, request_id, text));
                }
                Err(error) => {
                    if !retryable {
                        return Err(error);
                    }
                    last_error = Some(error);
                    continue;
                }
            }
        }
        if let Some((status, request_id, text)) = last_response {
            return Ok((status, request_id, text));
        }
        Err(last_error.unwrap_or_else(|| "no server endpoint configured".to_string()))
    }

    fn json_headers(content_type: bool) -> BTreeMap<String, String> {
        let mut headers = BTreeMap::new();
        headers.insert(VERSION_HEADER.to_string(), API_VERSION.to_string());
        if content_type {
            headers.insert("Content-Type".to_string(), "application/json".to_string());
        }
        headers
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
        let mut headers = Self::json_headers(true);
        headers.insert(AUTH_HEADER.to_string(), format!("Bearer {}", self.token));
        headers.insert(
            crate::server::IDEMPOTENCY_HEADER.to_string(),
            crate::server::new_idempotency_key(),
        );
        let (status, _, text) =
            self.execute_with_failover(Method::Post, path, &headers, Some(&body), None)?;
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
        let candidates = self.pool.candidates();
        let count = candidates.len();
        let mut last_error = None;
        for (position, (index, base)) in candidates.into_iter().enumerate() {
            let mut response = match self
                .agent
                .get(format!("{}/api/v2/media/blob/{}", base, url_encode(id)))
                .header(VERSION_HEADER, API_VERSION)
                .header(AUTH_HEADER, format!("Bearer {bearer}"))
                .call()
            {
                Ok(response) => response,
                Err(error) => {
                    last_error = Some(ClientError::Http(503, error.to_string()));
                    continue;
                }
            };
            let status = response.status().as_u16();
            if matches!(status, 502..=504) && position + 1 < count {
                last_error = Some(ClientError::Http(
                    status,
                    format!("endpoint {base} unavailable"),
                ));
                continue;
            }
            self.pool.mark_active(index);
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
            return response
                .body_mut()
                .with_config()
                .limit(crate::media::MAX_VIDEO_BYTES as u64)
                .read_to_vec()
                .map_err(|error| ClientError::Decode(error.to_string()));
        }
        Err(last_error.unwrap_or(ClientError::Http(
            503,
            "no server endpoint configured".into(),
        )))
    }
}

impl RequestTransport for RemoteRest {
    fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
        match self.execute_with_failover(
            request.method,
            &request.path,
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
        Self::connect_endpoints(&[base.to_string()], token)
    }

    /// Connect with ordered failover endpoints (spec 0674). The REST client
    /// and WebSocket share the endpoint pool and active-node selection.
    pub fn connect_endpoints(endpoints: &[String], token: &str) -> Result<Self, String> {
        if endpoints.is_empty() {
            return Err("enter at least one server URL".to_string());
        }
        for endpoint in endpoints {
            validate_remote_url(endpoint.trim())?;
        }
        let rest = RemoteRest::connect_endpoints(endpoints, token);
        let workspace_id = Client::with_token(rest.clone(), token)
            .workspace()
            .map_err(|error| error.to_string())?
            .settings
            .id;
        let (realtime_tx, realtime_rx) = broadcast::channel(256);
        let (ws_tx, ws_rx) = mpsc::channel(64);
        let pending_awareness = Arc::new(PendingAwareness::new());
        spawn_ws(
            rest.pool(),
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

    /// The active endpoint after transport failover.
    pub fn base_url(&self) -> String {
        self.rest.base_url()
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
