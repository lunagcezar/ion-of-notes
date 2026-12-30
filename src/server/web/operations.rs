use super::*;

pub(super) async fn health() -> Response {
    let mut response = r#"{"data":"ok","error":null}"#.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/json; charset=utf-8"),
    );
    response
}

/// Readiness probe: the process is up, the router is serving and upload
/// storage is writable and inside the configured data root.
pub(super) async fn ready(State(state): State<AppState>) -> Response {
    let server = Arc::clone(&state.server);
    let storage = tokio::task::spawn_blocking(move || server.lock_or_log().validate_readiness())
        .await
        .unwrap_or_else(|error| Err(std::io::Error::other(error)));
    let (status, body) = match storage {
        Ok(()) => (
            StatusCode::OK,
            r#"{"data":"ready","error":null}"#.to_string(),
        ),
        Err(error) => (
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({
                "data": null,
                "error": format!("upload storage unavailable: {error}"),
            })
            .to_string(),
        ),
    };
    let mut response = (status, body).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/json; charset=utf-8"),
    );
    response
}

/// Minimal Prometheus text exposition for uptime, request volume, workspace
/// size, sync cursor and webhook outbox state.
pub(super) async fn metrics(State(state): State<AppState>) -> Response {
    let uptime = state.started.elapsed().as_secs();
    let requests = state.requests.load(Ordering::Relaxed);
    let server = Arc::clone(&state.server);
    let snapshot = tokio::task::spawn_blocking(move || {
        let server = server.lock_or_log();
        let stats = server.webhook_stats();
        let idempotency = server.idempotency_cache_stats();
        let recovery = server.cluster_recovery_metrics();
        (
            stats.pending,
            stats.dead_letters,
            stats.deliveries,
            server.workspace.pages.len(),
            server.workspace.block_count(),
            server.collab.members.len(),
            server.workspace.version,
            server.collab.next_seq.saturating_sub(1),
            server.request_log().len(),
            server.upload_usage(),
            server.upload_quota_remaining(),
            server.async_persistence_failures(),
            idempotency,
            recovery,
        )
    })
    .await
    .ok();
    let (
        pending,
        dead_letters,
        deliveries,
        pages,
        blocks,
        members,
        version,
        sync_seq,
        request_log,
        upload_bytes,
        upload_free,
        async_persistence_failures,
        idempotency,
        recovery,
    ) = snapshot.unwrap_or((
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        crate::server::IdempotencyCacheStats::default(),
        crate::cluster::RecoveryMetrics::default(),
    ));
    let body = format!(
        "# HELP ion_of_notes_up Whether the server process is running.\n\
         # TYPE ion_of_notes_up gauge\n\
         ion_of_notes_up 1\n\
         # HELP ion_of_notes_uptime_seconds Process uptime in seconds.\n\
         # TYPE ion_of_notes_uptime_seconds gauge\n\
         ion_of_notes_uptime_seconds {uptime}\n\
         # HELP ion_of_notes_http_requests_total API requests handled since start.\n\
         # TYPE ion_of_notes_http_requests_total counter\n\
         ion_of_notes_http_requests_total {requests}\n\
         # HELP ion_of_notes_webhook_pending Aggregated webhook events waiting to flush.\n\
         # TYPE ion_of_notes_webhook_pending gauge\n\
         ion_of_notes_webhook_pending {pending}\n\
         # HELP ion_of_notes_webhook_dead_letters Deliveries that exhausted retries.\n\
         # TYPE ion_of_notes_webhook_dead_letters gauge\n\
         ion_of_notes_webhook_dead_letters {dead_letters}\n\
         # HELP ion_of_notes_webhook_deliveries_total Delivery records created.\n\
         # TYPE ion_of_notes_webhook_deliveries_total counter\n\
         ion_of_notes_webhook_deliveries_total {deliveries}\n\
         # HELP ion_of_notes_pages Current page count.\n\
         # TYPE ion_of_notes_pages gauge\n\
         ion_of_notes_pages {pages}\n\
         # HELP ion_of_notes_blocks Current block count (pages count as one).\n\
         # TYPE ion_of_notes_blocks gauge\n\
         ion_of_notes_blocks {blocks}\n\
         # HELP ion_of_notes_members Current workspace member count.\n\
         # TYPE ion_of_notes_members gauge\n\
         ion_of_notes_members {members}\n\
         # HELP ion_of_notes_workspace_version Current workspace version.\n\
         # TYPE ion_of_notes_workspace_version gauge\n\
         ion_of_notes_workspace_version {version}\n\
         # HELP ion_of_notes_sync_seq Latest synchronization-log sequence.\n\
         # TYPE ion_of_notes_sync_seq gauge\n\
         ion_of_notes_sync_seq {sync_seq}\n\
         # HELP ion_of_notes_request_log_entries In-memory v2 request-log entries.\n\
         # TYPE ion_of_notes_request_log_entries gauge\n\
         ion_of_notes_request_log_entries {request_log}\n\
         # HELP ion_of_notes_upload_bytes Bytes stored in the workspace upload directory.\n\
         # TYPE ion_of_notes_upload_bytes gauge\n\
         ion_of_notes_upload_bytes {upload_bytes}\n\
         # HELP ion_of_notes_upload_quota_remaining Remaining upload bytes before the quota.\n\
         # TYPE ion_of_notes_upload_quota_remaining gauge\n\
         ion_of_notes_upload_quota_remaining {upload_free}\n\
         # HELP ion_of_notes_poisoned_locks_total Mutexes found poisoned and recovered.\n\
         # TYPE ion_of_notes_poisoned_locks_total counter\n\
         ion_of_notes_poisoned_locks_total {poisoned}\n\
         # HELP ion_of_notes_async_persistence_failures_total Background writes that failed.\n\
         # TYPE ion_of_notes_async_persistence_failures_total counter\n\
         ion_of_notes_async_persistence_failures_total {async_persistence_failures}\n\
         # HELP ion_of_notes_idempotency_cache_entries In-memory idempotency response cache entries.\n\
         # TYPE ion_of_notes_idempotency_cache_entries gauge\n\
         ion_of_notes_idempotency_cache_entries {idempotency_entries}\n\
         # HELP ion_of_notes_idempotency_cache_bytes In-memory idempotency response cache bytes.\n\
         # TYPE ion_of_notes_idempotency_cache_bytes gauge\n\
         ion_of_notes_idempotency_cache_bytes {idempotency_bytes}\n\
         # HELP ion_of_notes_idempotency_cache_max_entries Configured entry budget.\n\
         # TYPE ion_of_notes_idempotency_cache_max_entries gauge\n\
         ion_of_notes_idempotency_cache_max_entries {idempotency_max_entries}\n\
         # HELP ion_of_notes_idempotency_cache_max_bytes Configured byte budget.\n\
         # TYPE ion_of_notes_idempotency_cache_max_bytes gauge\n\
         ion_of_notes_idempotency_cache_max_bytes {idempotency_max_bytes}\n\
         # HELP ion_of_notes_idempotency_cache_retention_seconds Configured receipt retention.\n\
         # TYPE ion_of_notes_idempotency_cache_retention_seconds gauge\n\
         ion_of_notes_idempotency_cache_retention_seconds {idempotency_retention}\n\
         # HELP ion_of_notes_idempotency_cache_evictions_total Cache entries evicted by bounds.\n\
         # TYPE ion_of_notes_idempotency_cache_evictions_total counter\n\
         ion_of_notes_idempotency_cache_evictions_total {idempotency_evictions}\n\
         # HELP ion_of_notes_idempotency_cache_expired_total Cache entries expired by retention.\n\
         # TYPE ion_of_notes_idempotency_cache_expired_total counter\n\
         ion_of_notes_idempotency_cache_expired_total {idempotency_expired}\n\
         # HELP ion_of_notes_cluster_reseed_applied_total Authoritative collaborative reseeds applied.\n\
         # TYPE ion_of_notes_cluster_reseed_applied_total counter\n\
         ion_of_notes_cluster_reseed_applied_total {reseed_applied}\n\
         # HELP ion_of_notes_cluster_reseed_missing_total Authoritative updates missing for expected documents.\n\
         # TYPE ion_of_notes_cluster_reseed_missing_total counter\n\
         ion_of_notes_cluster_reseed_missing_total {reseed_missing}\n\
         # HELP ion_of_notes_cluster_local_generation_reconstructions_total Local CRDT generations reconstructed.\n\
         # TYPE ion_of_notes_cluster_local_generation_reconstructions_total counter\n\
         ion_of_notes_cluster_local_generation_reconstructions_total {local_reconstructions}\n\
         # HELP ion_of_notes_cluster_incompatible_generations_total Incompatible or invalid CRDT generation updates.\n\
         # TYPE ion_of_notes_cluster_incompatible_generations_total counter\n\
         ion_of_notes_cluster_incompatible_generations_total {incompatible_generations}\n\
         # HELP ion_of_notes_cluster_documents_requiring_reload_total Documents that fell back to authoritative reload.\n\
         # TYPE ion_of_notes_cluster_documents_requiring_reload_total counter\n\
         ion_of_notes_cluster_documents_requiring_reload_total {documents_reloading}\n\
         # HELP ion_of_notes_cluster_recovery_failures_total Distributed recovery fallbacks that failed.\n\
         # TYPE ion_of_notes_cluster_recovery_failures_total counter\n\
         ion_of_notes_cluster_recovery_failures_total {recovery_failures}\n\
         # HELP ion_of_notes_cluster_recovery_completed_total Completed cluster reset recoveries.\n\
         # TYPE ion_of_notes_cluster_recovery_completed_total counter\n\
         ion_of_notes_cluster_recovery_completed_total {recovery_completions}\n\
         # HELP ion_of_notes_cluster_recovery_latency_microseconds_total Cumulative cluster recovery latency.\n\
         # TYPE ion_of_notes_cluster_recovery_latency_microseconds_total counter\n\
         ion_of_notes_cluster_recovery_latency_microseconds_total {recovery_micros_total}\n\
         # HELP ion_of_notes_cluster_recovery_latency_microseconds_max Maximum observed recovery latency.\n\
         # TYPE ion_of_notes_cluster_recovery_latency_microseconds_max gauge\n\
         ion_of_notes_cluster_recovery_latency_microseconds_max {recovery_micros_max}\n\
         # HELP ion_of_notes_cluster_recovery_outstanding Outstanding cluster recoveries.\n\
         # TYPE ion_of_notes_cluster_recovery_outstanding gauge\n\
         ion_of_notes_cluster_recovery_outstanding {recovery_outstanding}\n",
        idempotency_entries = idempotency.entries,
        idempotency_bytes = idempotency.bytes,
        idempotency_max_entries = idempotency.max_entries,
        idempotency_max_bytes = idempotency.max_bytes,
        idempotency_retention = idempotency.retention_secs,
        idempotency_evictions = idempotency.evictions,
        idempotency_expired = idempotency.expired,
        poisoned = crate::lock::POISONED_LOCKS.load(Ordering::Relaxed),
        reseed_applied = recovery.authoritative_reseed_applications,
        reseed_missing = recovery.missing_reseed_updates,
        local_reconstructions = recovery.local_generation_reconstructions,
        incompatible_generations = recovery.incompatible_generations,
        documents_reloading = recovery.documents_requiring_reload,
        recovery_failures = recovery.recovery_failures,
        recovery_completions = recovery.recovery_completions,
        recovery_micros_total = recovery.recovery_completion_micros_total,
        recovery_micros_max = recovery.max_recovery_micros,
        recovery_outstanding = recovery.outstanding_recoveries,
    );
    let mut response = body.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("text/plain; version=0.0.4"),
    );
    response
}
