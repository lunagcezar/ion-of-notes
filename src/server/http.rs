//! Loopback HTTP listener handoff.
//!
//! All request parsing and response formatting live in the Axum adapter
//! (`server/web`); this module only binds a listener and hands it to Axum so
//! the loopback and `--serve` paths share one HTTP implementation (spec-121,
//! spec-378).

use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::{ApiResponse, WorkspaceServer};

/// The error body is the single source of truth: when it carries
/// `additional_data.retry_after`, the HTTP adapters emit the standard
/// `Retry-After` header (spec-037, spec-038).
pub(crate) fn retry_after_seconds(response: &ApiResponse) -> Option<u64> {
    if !matches!(response.status, 429 | 503 | 529) {
        return None;
    }
    serde_json::from_str::<serde_json::Value>(&response.body)
        .ok()
        .and_then(|body| {
            body.get("additional_data")?
                .get("retry_after")?
                .as_str()?
                .parse()
                .ok()
        })
}

/// Serve connections from an already-bound listener through the Axum adapter.
pub fn serve_on(listener: TcpListener, server: WorkspaceServer) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        listener.set_nonblocking(true)?;
        let listener = tokio::net::TcpListener::from_std(listener)?;
        let server = Arc::new(Mutex::new(server));
        axum::serve(listener, super::web::router_with_server(server)).await
    })
}

/// Blocking loopback API server. Only used by `--serve`.
pub fn serve_forever(addr: &str, server: WorkspaceServer) -> std::io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    println!("ion-of-notes API listening on http://{addr}");
    serve_on(listener, server)
}
