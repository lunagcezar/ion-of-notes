//! Axum HTTP adapter for the self-hosted API (spec-038).
//!
//! This is an infrastructure module: it translates HTTP requests into the
//! transport-neutral [`ApiRequest`](super::ApiRequest), calls the existing
//! `WorkspaceServer` through the `WorkspaceApi` seam, and translates the
//! response back. No Axum type leaks into the domain or application core.
//!
//! The synchronous server runs in `spawn_blocking` behind a mutex, so the
//! Tokio reactor is never blocked by workspace work.

use super::http::retry_after_seconds;
use super::realtime::{ClientMessage, PresenceMember, RealtimeHub, ServerMessage};
use super::{
    ApiRequest, ApiResponse, Connection, Method, RequestTransport, WorkspaceServer,
    WorkspaceSnapshot, parse_bearer,
};
use crate::collab::Change;
use crate::lock::LockExt;

mod http;
mod operations;
mod web_app;
mod websocket;

use axum::Router;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use http::handle;
use operations::{health, metrics, ready};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;
use websocket::ws_handler;

/// Transport-level cap for JSON contract bodies. Binary upload routes use
/// their route-specific media policy via `limits::binary_body_limit`.
const MAX_BODY_BYTES: usize = 6 * 1024 * 1024;
/// Upper bound for one HTTP request (the synchronous server runs in
/// `spawn_blocking`, so this protects the proxy from hung requests).
const REQUEST_TIMEOUT_SECS: u64 = 30;

#[derive(Clone)]
struct AppState {
    server: Arc<Mutex<WorkspaceServer>>,
    /// Immutable workspace snapshot for read-only routes (spec-111, spec-150).
    snapshot: Arc<RwLock<Option<WorkspaceSnapshot>>>,
    started: Instant,
    requests: Arc<AtomicU64>,
}

/// Reuse the cached read snapshot until the workspace or collaboration version
/// changes, otherwise clone both documents once (while the caller holds the
/// server lock) and cache the pair.
pub(crate) fn workspace_snapshot(
    server: &WorkspaceServer,
    cache: &RwLock<Option<WorkspaceSnapshot>>,
) -> WorkspaceSnapshot {
    let version = server.workspace.version;
    let collab_version = server.collab.version;
    if let Ok(guard) = cache.read()
        && let Some(cached) = guard.as_ref()
        && cached.version == version
        && cached.collab_version == collab_version
    {
        return cached.clone();
    }
    let snapshot = WorkspaceSnapshot {
        workspace: Arc::new(server.workspace.clone()),
        collab: Arc::new(server.collab.clone()),
        version,
        collab_version,
    };
    if let Ok(mut guard) = cache.write() {
        *guard = Some(snapshot.clone());
    }
    snapshot
}

/// Build the Axum router around one server instance.
///
/// The router is intentionally a fallback: the existing `WorkspaceServer`
/// already owns routing, versioning, auth and capabilities. The adapter only
/// translates the transport.
pub fn router(server: WorkspaceServer) -> Router {
    router_with_server(Arc::new(Mutex::new(server)))
}

/// Build the router around an already shared server (tests, embedding).
pub fn router_with_server(server: Arc<Mutex<WorkspaceServer>>) -> Router {
    let (snapshot, clustered, has_maintenance) = {
        let guard = server.lock_or_log();
        let snapshot = guard.snapshot_cell();
        guard.enable_read_snapshots();
        let clustered = guard.has_cluster();
        let has_maintenance = guard.cluster_maintenance().is_some();
        (snapshot, clustered, has_maintenance)
    };
    if clustered {
        let startup = Arc::clone(&server);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn_blocking(move || {
                let mut guard = startup.lock_or_log();
                if let Err(error) = guard.cluster_pull_events() {
                    tracing::error!(%error, "cluster event pull failed during router startup");
                }
            });
        }
        spawn_cluster_bridge(Arc::clone(&server));
    }
    if has_maintenance {
        spawn_cluster_maintenance(Arc::clone(&server));
    }
    let state = AppState {
        server,
        snapshot,
        started: Instant::now(),
        requests: Arc::new(AtomicU64::new(0)),
    };
    Router::new()
        .route(
            "/",
            get(|| async { axum::response::Redirect::temporary("/app") }),
        )
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/portal.js", get(web_app::portal_js))
        .route("/portal.css", get(web_app::portal_css))
        .route("/account", get(web_app::portal_html))
        .route("/auth/verify-email", get(web_app::portal_html))
        .route("/auth/reset-password", get(web_app::portal_html))
        .route("/invite", get(web_app::portal_html))
        .route("/download", get(web_app::portal_html))
        .route("/admin", get(web_app::portal_html))
        .route("/app", get(web_app::app_html))
        .route("/app.js", get(web_app::app_js))
        .route("/app.css", get(web_app::app_css))
        .route("/app.webmanifest", get(web_app::app_manifest))
        .route("/push-worker.js", get(web_app::push_worker))
        .route("/api/v2/media/blob/{id}", get(http::media_blob))
        .route("/ws/workspace/{id}", get(ws_handler))
        .fallback(handle)
        .layer(DefaultBodyLimit::max(
            crate::media::MAX_VIDEO_BYTES.max(MAX_BODY_BYTES),
        ))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(REQUEST_TIMEOUT_SECS),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Liveness probe. Kept separate from `/ready` so healthchecks do not count as
/// API traffic in `/metrics`.
pub fn serve_axum(addr: &str, server: WorkspaceServer) -> std::io::Result<()> {
    serve_axum_until(addr, server, |_| {}, shutdown_signal(), false)
}

pub(crate) fn serve_axum_until(
    addr: &str,
    server: WorkspaceServer,
    listening: impl FnOnce(std::net::SocketAddr),
    stop: impl Future<Output = ()> + Send + 'static,
    local_admin: bool,
) -> std::io::Result<()> {
    ensure_bind_is_safe(addr, server.requires_auth())?;
    init_tracing();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(std::io::Error::other)?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(addr).await?;
        let local = listener.local_addr()?;
        println!("ion-of-notes API listening on http://{local}");
        let shared = Arc::new(Mutex::new(server));
        super::email_notifications::configure_email(&shared);
        super::browser_push::configure(&shared);
        spawn_webhook_worker(Arc::clone(&shared));
        let mut app = router_with_server(shared);
        if local_admin {
            app = app.route("/admin", axum::routing::get(local_administration));
        }
        listening(local);
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(stop)
        .await
    })
}

async fn local_administration(
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>,
) -> Result<axum::response::Html<&'static str>, StatusCode> {
    if !peer.ip().is_loopback() {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(axum::response::Html(include_str!(
        "server-administration.html"
    )))
}

/// Poll shared cluster events and publish them to local realtime subscribers.
fn spawn_cluster_bridge(server: Arc<Mutex<WorkspaceServer>>) {
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let weak = Arc::downgrade(&server);
    handle.spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(50));
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let Some(server) = weak.upgrade() else {
                break;
            };
            let _ = tokio::task::spawn_blocking(move || {
                if let Err(error) = server.lock_or_log().cluster_pull_events() {
                    tracing::warn!(%error, "cluster event pull failed; will retry");
                }
            })
            .await;
        }
    });
}

/// Periodically run bounded cluster maintenance (durable deferred ownership
/// cleanup and resumable publication-identity pruning) without holding the
/// shared server mutex. The cursor advances across runs while work remains
/// (spec 557).
fn spawn_cluster_maintenance(server: Arc<Mutex<WorkspaceServer>>) {
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let weak = Arc::downgrade(&server);
    handle.spawn(async move {
        let Some(interval) = weak
            .upgrade()
            .map(|server| server.lock_or_log().cluster_maintenance_interval())
        else {
            return;
        };
        let mut ticker = tokio::time::interval(interval);
        let mut cursor: Option<String> = None;
        loop {
            ticker.tick().await;
            let Some(server) = weak.upgrade() else {
                break;
            };
            let maintenance = server.lock_or_log().cluster_maintenance();
            let Some(maintenance) = maintenance else {
                continue;
            };
            let after = cursor.clone();
            let result = tokio::task::spawn_blocking(move || {
                maintenance.run_cluster_maintenance(after.as_deref())
            })
            .await;
            match result {
                Ok(Ok(report)) => {
                    if report.has_more {
                        cursor = report.next_cursor;
                    } else {
                        cursor = None;
                    }
                    if report.deferred_cleanups_resolved > 0
                        || report.publications_deleted > 0
                        || report.has_more
                    {
                        tracing::debug!(
                            deferred = report.deferred_cleanups_resolved,
                            deleted = report.publications_deleted,
                            has_more = report.has_more,
                            "cluster maintenance slice"
                        );
                    }
                }
                Ok(Err(error)) => {
                    tracing::warn!(%error, "cluster maintenance failed; will retry");
                }
                Err(error) => {
                    tracing::warn!(%error, "cluster maintenance task failed; will retry");
                }
            }
        }
    });
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Periodically flush aggregated webhooks and retry failed deliveries.
///
/// Worker lease claim, renewal and release run through a cloned
/// `ClusterWiring` after releasing the shared server mutex, so database
/// coordination cannot block unrelated HTTP requests (spec 555).
fn spawn_webhook_worker(server: Arc<Mutex<WorkspaceServer>>) {
    let interval = std::env::var("ION_OF_NOTES_WEBHOOK_INTERVAL_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(30)
        .max(1);
    let ttl_ms = interval.saturating_mul(3_000).max(60_000);
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(interval));
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let shared = Arc::clone(&server);
            let prepared = tokio::task::spawn_blocking(move || {
                let now = now_ms();
                let (cluster, workspace_id) = {
                    let mut guard = shared.lock_or_log();
                    if let Err(error) = guard.require_current_cluster_events() {
                        tracing::warn!(%error, "webhook worker cluster event pull failed");
                        return None;
                    }
                    (guard.cluster_wiring(), guard.workspace.settings.id.clone())
                };
                let lease = if let Some(cluster) = &cluster {
                    let job = format!("webhooks:{workspace_id}");
                    match cluster.claim_worker(&job, now, ttl_ms) {
                        Ok(Some(lease)) => Some(lease),
                        Ok(None) => return None,
                        Err(error) => {
                            tracing::warn!(%error, "webhook worker lease claim failed");
                            return None;
                        }
                    }
                } else {
                    None
                };
                let prepared = {
                    let mut guard = shared.lock_or_log();
                    if let Err(error) = guard.require_current_cluster_events() {
                        tracing::warn!(%error, "webhook worker cluster event pull failed");
                        None
                    } else {
                        guard.flush_webhooks();
                        let sender = guard.webhook_sender();
                        let jobs = guard.prepare_webhook_deliveries();
                        Some((sender, jobs))
                    }
                };
                let Some((sender, jobs)) = prepared else {
                    if let (Some(cluster), Some(lease)) = (&cluster, &lease)
                        && let Err(error) = cluster.release_worker(lease)
                    {
                        tracing::warn!(%error, "webhook worker lease release failed");
                    }
                    return None;
                };
                Some((sender, jobs, cluster, lease))
            })
            .await;
            let Ok(Some((sender, jobs, cluster, lease))) = prepared else {
                continue;
            };
            // Sending happens outside the workspace lock and on the blocking
            // pool, so synchronous DNS/HTTP cannot occupy a Tokio worker
            // (spec-155).
            tracing::debug!(jobs = jobs.len(), "webhook worker cycle");
            let results = tokio::task::spawn_blocking(move || {
                jobs.into_iter()
                    .map(|job| job.send(sender.as_ref()))
                    .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            let shared = Arc::clone(&server);
            let _ = tokio::task::spawn_blocking(move || {
                let active = match (cluster, lease) {
                    (Some(cluster), Some(lease)) => {
                        match cluster.renew_worker(&lease, now_ms(), ttl_ms) {
                            Ok(Some(renewed)) => Some((cluster, renewed)),
                            Ok(None) => {
                                tracing::warn!(
                                    "webhook worker lost its lease; discarding stale results"
                                );
                                return;
                            }
                            Err(error) => {
                                tracing::warn!(%error, "webhook worker lease renewal failed");
                                return;
                            }
                        }
                    }
                    (None, None) => None,
                    _ => {
                        tracing::warn!("webhook worker lease state incomplete; discarding results");
                        return;
                    }
                };
                {
                    let mut guard = shared.lock_or_log();
                    guard.apply_webhook_delivery_results(results);
                }
                if let Some((cluster, lease)) = active
                    && let Err(error) = cluster.release_worker(&lease)
                {
                    tracing::warn!(%error, "webhook worker lease release failed");
                }
            })
            .await;
        }
    });
}

/// Refuse to expose an unauthenticated server beyond loopback.
///
/// `NoAuthStore` is the local, in-process demo mode. Binding it to a network
/// interface would publish the known demo owner connection. Production must
/// use the SQLite/session store; development can opt in explicitly.
fn ensure_bind_is_safe(addr: &str, requires_auth: bool) -> std::io::Result<()> {
    if requires_auth || bind_is_loopback(addr) {
        return Ok(());
    }
    let allow_insecure = std::env::var("ION_OF_NOTES_ALLOW_INSECURE_SERVER")
        .ok()
        .as_deref()
        == Some("1");
    if allow_insecure {
        eprintln!(
            "warning: serving the unauthenticated local API on {addr}; set ION_OF_NOTES_ALLOW_INSECURE_SERVER=1 only for isolated development"
        );
        return Ok(());
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "refusing to bind the unauthenticated local API to a non-loopback address; use --database with an owner password or set ION_OF_NOTES_ALLOW_INSECURE_SERVER=1 for isolated development",
    ))
}

fn bind_is_loopback(addr: &str) -> bool {
    let host = if let Some(rest) = addr.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        addr.rsplit_once(':').map(|(host, _)| host).unwrap_or(addr)
    };
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

pub(crate) async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        let mut terminate = match signal(SignalKind::terminate()) {
            Ok(signal) => signal,
            Err(error) => {
                eprintln!("failed to listen for SIGTERM: {error}");
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        if let Err(error) = tokio::signal::ctrl_c().await {
            eprintln!("failed to listen for Ctrl+C: {error}");
        }
    }
}
