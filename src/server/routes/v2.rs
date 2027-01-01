//! v2 request pipeline: version, auth, limits, capability, then the shared
//! resource handlers.

use super::super::contract::{
    CODE_CONFLICT, CODE_MUTATION_RESPONSE_UNAVAILABLE, CODE_NOT_FOUND, CODE_SERVICE_OVERLOAD,
    CODE_SERVICE_UNAVAILABLE, CODE_VALIDATION_ERROR, RequestLogEntry, new_request_id,
};
use super::super::error::handler_error;
use super::super::response::{json, v2_error, write_timeout_response};
use super::super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use super::pipeline;
use crate::cluster::{ClusterMutationIdentity, ClusterMutationOutcome, CommittedMutationResource};
use crate::lock::LockExt;

const IDEMPOTENCY_HEADER: &str = "idempotency-key";

impl WorkspaceServer {
    /// Reject plaintext content routes for an E2EE workspace (spec 606).
    pub(crate) fn reject_plaintext_e2ee_route(
        &self,
        path: &str,
        request_id: &str,
    ) -> Result<(), ApiResponse> {
        if self.workspace.settings.content_mode != crate::model::WorkspaceContentMode::E2ee {
            return Ok(());
        }
        const FORBIDDEN_PREFIXES: &[&str] = &[
            "/api/v2/workspace",
            "/api/v2/pages",
            "/api/v2/blocks",
            "/api/v2/search",
            "/api/v2/export",
            "/api/v2/databases",
            "/api/v2/data_sources",
            "/api/v2/views",
            "/api/v2/comments",
            "/api/v2/templates",
            "/api/v2/crdt",
            "/api/v2/sync",
            "/api/v2/file_uploads",
            "/api/v2/media",
        ];
        if FORBIDDEN_PREFIXES
            .iter()
            .any(|prefix| path == *prefix || path.starts_with(&format!("{prefix}/")))
        {
            return Err(v2_error(
                400,
                CODE_VALIDATION_ERROR,
                "workspace is end-to-end encrypted; plaintext content routes are disabled",
                request_id,
                None,
            ));
        }
        Ok(())
    }

    /// Dispatch a v2 request: version, auth, capability, then the shared v1
    /// use case. The v2 layer changes the envelope/error shape and adds a
    /// request id; it does not duplicate the business logic.
    /// Prepare a v2 GET that can be served from an immutable snapshot.
    ///
    /// Runs the same version, auth, rate-limit, capability and route
    /// authorization checks as `handle_v2`, then returns the snapshot so the
    /// HTTP adapter can project and serialize after releasing the lock
    /// (spec-150).
    pub(crate) fn prepare_v2_read(
        &mut self,
        request: &ApiRequest,
        request_id: &str,
        cache: &std::sync::RwLock<Option<crate::server::WorkspaceSnapshot>>,
    ) -> Result<crate::server::V2ReadContext, ApiResponse> {
        let (path, query) = match request.path.split_once('?') {
            Some((p, q)) => (p, q),
            None => (request.path.as_str(), ""),
        };
        pipeline::check_version(request, request_id)?;
        let connection = pipeline::authenticate(self, request, request_id)?;
        self.set_actor(&connection.member_id);
        pipeline::check_runtime(self, &connection, request, path, request_id, false)?;
        pipeline::check_capability(&connection, request, path, request_id)?;
        pipeline::check_authorization(self, &connection, request, path, request_id)?;
        self.reject_plaintext_e2ee_route(path, request_id)?;
        // Mirrors `handle_v2_inner`: generated defaults are part of the
        // workspace view, and a change bumps the snapshot version.
        let before = (
            self.workspace.databases.len(),
            self.workspace.data_sources.len(),
            self.workspace.views.len(),
        );
        self.workspace.ensure_data_sources();
        self.workspace.ensure_views();
        if before
            != (
                self.workspace.databases.len(),
                self.workspace.data_sources.len(),
                self.workspace.views.len(),
            )
        {
            self.workspace.bump_version();
        }
        let snapshot = crate::server::web::workspace_snapshot(self, cache);
        Ok(crate::server::V2ReadContext {
            request_id: request_id.to_string(),
            connection,
            path: path.to_string(),
            query: query.to_string(),
            snapshot,
        })
    }

    /// Authenticate and charge the rate budget of a binary upload before the
    /// HTTP adapter reads its body. Returns the rejection response, if any.
    pub(crate) fn preflight_binary_upload(&mut self, request: &ApiRequest) -> Option<ApiResponse> {
        let request_id = new_request_id();
        let (path, _query) = match request.path.split_once('?') {
            Some((p, q)) => (p, q),
            None => (request.path.as_str(), ""),
        };
        let result = (|| -> Result<(), ApiResponse> {
            pipeline::check_version(request, &request_id)?;
            let connection = pipeline::authenticate(self, request, &request_id)?;
            self.set_actor(&connection.member_id);
            pipeline::check_runtime(self, &connection, request, path, &request_id, false)?;
            pipeline::check_capability(&connection, request, path, &request_id)?;
            pipeline::check_authorization(self, &connection, request, path, &request_id)?;
            Ok(())
        })();
        match result {
            Ok(()) => None,
            Err(response) => {
                let status = response.status;
                self.record_request(request, status, &request_id);
                Some(ApiResponse {
                    request_id: Some(request_id),
                    ..response
                })
            }
        }
    }

    pub(super) fn handle_v2_with_rate(
        &mut self,
        request: &ApiRequest,
        rate_charged: bool,
    ) -> ApiResponse {
        let request_id = new_request_id();
        let (path, query) = match request.path.split_once('?') {
            Some((p, q)) => (p, q),
            None => (request.path.as_str(), ""),
        };
        let is_write = !matches!(request.method, Method::Get);
        let timed_out = is_write && self.runtime.simulate_write_timeout;
        if timed_out {
            self.runtime.simulate_write_timeout = false;
        }
        let response = self
            .handle_v2_inner(request, path, query, &request_id, rate_charged)
            .unwrap_or_else(|error| error);
        let response = if timed_out && (200..300).contains(&response.status) {
            let key = self
                .has_cluster()
                .then(|| request.header(IDEMPOTENCY_HEADER))
                .flatten();
            write_timeout_response(&response, &request_id, key)
        } else {
            response
        };
        let status = response.status;
        let response = ApiResponse {
            request_id: Some(request_id.clone()),
            ..response
        };
        self.runtime.request_log.push(RequestLogEntry {
            request_id,
            method: request.method.as_str().to_string(),
            path: request.path.clone(),
            status,
        });
        if self.runtime.request_log.len() > self.runtime.request_log_cap {
            let excess = self.runtime.request_log.len() - self.runtime.request_log_cap;
            self.runtime.request_log.drain(0..excess);
        }
        response
    }

    pub(super) fn handle_v2_inner(
        &mut self,
        request: &ApiRequest,
        path: &str,
        query: &str,
        request_id: &str,
        rate_charged: bool,
    ) -> Result<ApiResponse, ApiResponse> {
        pipeline::check_version(request, request_id)?;

        if request.method == Method::Post && path == "/api/v2/auth/login" {
            pipeline::check_login_rate(self, request, request_id)?;
            return Ok(self.login(request, request_id));
        }
        if request.method == Method::Post && path == "/api/v2/auth/register" {
            pipeline::check_login_rate(self, request, request_id)?;
            return Ok(self.register(request, request_id));
        }
        if let Some(response) = self.handle_public_email_token_routes(request, path, request_id) {
            return Ok(response);
        }

        let connection = pipeline::authenticate(self, request, request_id)?;
        // Attribute this request's writes to the authenticated member
        // (spec-142).
        self.set_actor(&connection.member_id);
        pipeline::check_runtime(self, &connection, request, path, request_id, rate_charged)?;
        pipeline::check_capability(&connection, request, path, request_id)?;
        self.ensure_persistence_ready().map_err(|error| {
            tracing::warn!(%error, "persistence recovery is incomplete");
            v2_error(
                503,
                CODE_SERVICE_UNAVAILABLE,
                "The workspace could not be recovered from durable storage.",
                request_id,
                None,
            )
        })?;
        let identity = self.v2_mutation_identity(request, path, &connection, request_id)?;
        if let Some(identity) = &identity {
            self.prepare_keyed_mutation().map_err(|error| {
                tracing::warn!(%error, "cannot recover previous async persistence failure");
                v2_error(
                    503,
                    CODE_SERVICE_UNAVAILABLE,
                    "The previous background write could not be recovered.",
                    request_id,
                    None,
                )
            })?;
            let stored = self.load_idempotent_response(identity).map_err(|error| {
                tracing::warn!(%error, "cannot read idempotent mutation response");
                v2_error(
                    503,
                    CODE_SERVICE_UNAVAILABLE,
                    "The mutation outcome is unavailable.",
                    request_id,
                    None,
                )
            })?;
            if let Some(stored) = stored {
                return self.replay_idempotent_response(
                    &identity.id,
                    &identity.fingerprint,
                    stored,
                    request_id,
                );
            }
            let outcome = self.load_committed_mutation(identity, request_id)?;
            if let Some(outcome) = outcome {
                return self.replay_committed_mutation(identity, outcome, request_id);
            }
        }
        pipeline::check_authorization(self, &connection, request, path, request_id)?;
        self.reject_plaintext_e2ee_route(path, request_id)?;
        let created_at = identity
            .as_ref()
            .map_or(0, |_| crate::server::unix_seconds());
        let defer_publication = identity.is_some() && self.persistence.async_writer.is_some();
        let baseline = defer_publication.then(|| (self.workspace.clone(), self.collab.clone()));
        let baseline_versions = baseline
            .as_ref()
            .map(|(workspace, collab)| (workspace.version, collab.version));
        if defer_publication {
            self.begin_deferred_publication();
        }
        let (response, resource) =
            match self.with_cluster_mutation(identity.clone(), created_at, |server| {
                server.dispatch_v2_resource(request, path, query, request_id, connection)
            }) {
                (Ok(response), resource) => (response, resource),
                (Err(error), _) => {
                    if defer_publication {
                        self.discard_deferred_publication();
                    }
                    return Err(error);
                }
            };
        if let Some(identity) = &identity
            && (200..300).contains(&response.status)
        {
            if self.persistence.async_writer.is_some()
                && let Err(error) = self.flush_persistence()
            {
                tracing::warn!(%error, "async keyed mutation persistence failed");
                let deferred_effects = if defer_publication {
                    self.take_deferred_publication()
                } else {
                    Vec::new()
                };
                if let Some((workspace, collab)) = baseline {
                    self.workspace = workspace;
                    self.collab = collab;
                    self.remember_persisted_workspace();
                }
                if let Some((workspace_version, collab_version)) = baseline_versions {
                    self.begin_pending_recovery(
                        identity,
                        workspace_version,
                        collab_version,
                        deferred_effects,
                    );
                }
                match self.reload_failed_async_mutation() {
                    Ok(Some(_outcome)) => {
                        if let Err(error) = self
                            .remember_idempotent_response(identity, &response, created_at, resource)
                        {
                            tracing::warn!(
                                %error,
                                "durable outcome confirmed but its response receipt was not cached"
                            );
                        }
                        return Ok(response);
                    }
                    Ok(None) | Err(_) => {
                        return Err(v2_error(
                            503,
                            CODE_SERVICE_UNAVAILABLE,
                            "The mutation outcome could not be durably confirmed.",
                            request_id,
                            None,
                        ));
                    }
                }
            }
            if defer_publication {
                self.commit_deferred_publication();
            }
            self.remember_idempotent_response(identity, &response, created_at, resource)
                .map_err(|error| {
                    tracing::warn!(%error, "cannot persist idempotent mutation response");
                    v2_error(
                        503,
                        CODE_SERVICE_UNAVAILABLE,
                        "The mutation outcome could not be recorded.",
                        request_id,
                        None,
                    )
                })?;
        } else if defer_publication {
            self.discard_deferred_publication();
        }
        Ok(response)
    }

    pub(in crate::server) fn load_committed_mutation(
        &self,
        identity: &ClusterMutationIdentity,
        request_id: &str,
    ) -> Result<Option<ClusterMutationOutcome>, ApiResponse> {
        if self.persistence.snapshot_store.is_none() && !self.has_cluster() {
            let key = Self::idempotent_response_key(&self.workspace.settings.id, identity);
            return self
                .runtime
                .idempotent_responses
                .lock_or_log()
                .admit_memory_mutation(&key, std::time::Instant::now())
                .map_err(|()| {
                    v2_error(
                        529,
                        CODE_SERVICE_OVERLOAD,
                        "The server has reached its in-memory mutation identity limit.",
                        request_id,
                        None,
                    )
                });
        }
        let load = || {
            self.cluster_mutation_outcome(identity)
                .map_err(std::io::Error::other)
        };
        let read = || {
            let outcome = load()?;
            if outcome.as_ref().is_some_and(|outcome| {
                outcome.created_at == 0 || self.mutation_receipt_expired(outcome.created_at)
            }) {
                // Preserve outcomes in use by queued publications. The store
                // decides transactionally whether the expired key is reusable.
                self.prune_idempotent_responses()?;
                return load();
            }
            Ok(outcome)
        };
        read().map_err(|error| {
            tracing::warn!(%error, "cannot read mutation outcome");
            v2_error(
                503,
                CODE_SERVICE_UNAVAILABLE,
                "The mutation outcome is unavailable.",
                request_id,
                None,
            )
        })
    }

    fn replay_committed_mutation(
        &self,
        identity: &ClusterMutationIdentity,
        outcome: ClusterMutationOutcome,
        request_id: &str,
    ) -> Result<ApiResponse, ApiResponse> {
        if outcome.identity.fingerprint != identity.fingerprint {
            return Err(v2_error(
                409,
                CODE_CONFLICT,
                "This idempotency key belongs to a different request.",
                request_id,
                None,
            ));
        }
        if let Some(response) = outcome.response {
            return self.replay_idempotent_response(
                &identity.id,
                &identity.fingerprint,
                crate::store::StoredIdempotentResponse {
                    fingerprint: outcome.identity.fingerprint,
                    status: response.status,
                    body: response.body,
                    created_at: 0,
                },
                request_id,
            );
        }
        let mut additional = serde_json::json!({
            "mutation_id": identity.id,
            "workspace_revision": outcome.workspace_revision,
            "collaboration_revision": outcome.collaboration_revision,
        });
        if let Some(resource) = &outcome.resource {
            additional["resource_kind"] = serde_json::json!(resource.resource_kind);
            additional["resource_id"] = serde_json::json!(resource.resource_id);
            additional["committed_revision"] = serde_json::json!(resource.committed_revision);
        }
        Err(v2_error(
            410,
            CODE_MUTATION_RESPONSE_UNAVAILABLE,
            "The mutation committed. Its original response is unavailable.",
            request_id,
            Some(additional),
        ))
    }

    fn idempotent_response_key(workspace_id: &str, identity: &ClusterMutationIdentity) -> String {
        format!("{workspace_id}:{}:{}", identity.member_id, identity.id)
    }

    pub(in crate::server) fn load_idempotent_response(
        &self,
        identity: &ClusterMutationIdentity,
    ) -> std::io::Result<Option<crate::store::StoredIdempotentResponse>> {
        let key = Self::idempotent_response_key(&self.workspace.settings.id, identity);
        if let Ok(mut cache) = self.runtime.idempotent_responses.lock()
            && let Some(stored) = cache.get(&key, std::time::Instant::now())
        {
            return Ok(Some(stored));
        }
        let Some(store) = self.persistence.snapshot_store.as_ref() else {
            return Ok(None);
        };
        let read = || {
            store.load_idempotent_response(
                &self.workspace.settings.id,
                &identity.member_id,
                &identity.id,
            )
        };
        let mut stored = read()?;
        if stored.as_ref().is_some_and(|receipt| {
            receipt.created_at == 0 || self.mutation_receipt_expired(receipt.created_at)
        }) {
            self.prune_idempotent_responses()?;
            stored = read()?;
        }
        let Some(stored) =
            stored.filter(|receipt| !self.mutation_receipt_expired(receipt.created_at))
        else {
            return Ok(None);
        };
        if let Ok(mut cache) = self.runtime.idempotent_responses.lock() {
            cache.insert(key, stored.clone(), std::time::Instant::now());
        }
        Ok(Some(stored))
    }

    fn mutation_receipt_expired(&self, created_at: u64) -> bool {
        let retention = self.runtime.idempotent_responses.lock_or_log().retention();
        super::super::mutation_receipt_expired(created_at, retention)
    }

    pub(in crate::server) fn remember_idempotent_response(
        &self,
        identity: &ClusterMutationIdentity,
        response: &ApiResponse,
        created_at: u64,
        resource: Option<CommittedMutationResource>,
    ) -> std::io::Result<()> {
        let stored = crate::store::StoredIdempotentResponse {
            fingerprint: identity.fingerprint.clone(),
            status: response.status,
            body: response.body.clone(),
            created_at,
        };
        if let Some(store) = self.persistence.snapshot_store.as_ref() {
            store.store_idempotent_response(
                &self.workspace.settings.id,
                &identity.member_id,
                &identity.id,
                &stored,
            )?;
        }
        let key = Self::idempotent_response_key(&self.workspace.settings.id, identity);
        {
            let now = std::time::Instant::now();
            let mut cache = self.runtime.idempotent_responses.lock_or_log();
            if self.persistence.snapshot_store.is_none() && !self.has_cluster() {
                cache.remember_memory_mutation(
                    &key,
                    ClusterMutationOutcome {
                        identity: identity.clone(),
                        workspace_revision: self.workspace.version,
                        collaboration_revision: self.collab.version,
                        created_at,
                        response: None,
                        resource,
                    },
                    now,
                );
            }
            cache.insert(key, stored, now);
        }
        let writes = self
            .runtime
            .idempotent_writes_since_prune
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        if writes.is_multiple_of(crate::server::IDEMPOTENCY_PRUNE_INTERVAL) {
            let _ = self.prune_idempotent_responses();
        }
        Ok(())
    }

    fn replay_idempotent_response(
        &self,
        mutation_id: &str,
        fingerprint: &str,
        stored: crate::store::StoredIdempotentResponse,
        request_id: &str,
    ) -> Result<ApiResponse, ApiResponse> {
        if stored.fingerprint != fingerprint {
            return Err(v2_error(
                409,
                CODE_CONFLICT,
                "This idempotency key belongs to a different request.",
                request_id,
                None,
            ));
        }
        let mut body = stored.body;
        if let Ok(mut envelope) = serde_json::from_str::<serde_json::Value>(&body)
            && let Some(data) = envelope
                .get_mut("data")
                .and_then(|value| value.as_object_mut())
        {
            data.insert("mutation_id".into(), serde_json::json!(mutation_id));
            data.insert(
                "workspace_revision".into(),
                serde_json::json!(self.workspace.version),
            );
            if let Ok(updated) = serde_json::to_string(&envelope) {
                body = updated;
            }
        }
        Ok(ApiResponse {
            status: if self.has_cluster() {
                200
            } else {
                stored.status
            },
            body,
            request_id: None,
        })
    }

    fn dispatch_v2_resource(
        &mut self,
        request: &ApiRequest,
        path: &str,
        query: &str,
        request_id: &str,
        connection: Connection,
    ) -> Result<ApiResponse, ApiResponse> {
        if request.method == Method::Get && path == "/api/v2/openapi.json" {
            return Ok(json(200, Envelope::ok(super::openapi::openapi_document())));
        }
        if let Some(response) = self
            .handle_v2_crdt(request, path, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_media(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_templates(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_auth(request, path, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }

        let before_defaults = (
            self.workspace.data_sources.len(),
            self.workspace.views.len(),
        );
        self.workspace.ensure_data_sources();
        self.workspace.ensure_views();
        if before_defaults
            != (
                self.workspace.data_sources.len(),
                self.workspace.views.len(),
            )
        {
            self.workspace.bump_version();
        }
        if let Some(response) = self
            .handle_v2_webhook(request, path, request_id)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_comments(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_user_file(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_view(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_database(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_block(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_shared(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }
        if let Some(response) = self
            .handle_v2_list(request, path, query, request_id, &connection)
            .map_err(|error| handler_error(error, request_id))?
        {
            return Ok(response);
        }

        Err(v2_error(
            404,
            CODE_NOT_FOUND,
            "unknown route",
            request_id,
            None,
        ))
    }

    fn v2_mutation_identity(
        &self,
        request: &ApiRequest,
        _path: &str,
        connection: &Connection,
        request_id: &str,
    ) -> Result<Option<ClusterMutationIdentity>, ApiResponse> {
        let Some(key) = request.header(IDEMPOTENCY_HEADER) else {
            return Ok(None);
        };
        if request.method == Method::Get {
            return Ok(None);
        }
        let id = uuid::Uuid::parse_str(key).map_err(|_| {
            v2_error(
                400,
                CODE_VALIDATION_ERROR,
                "Idempotency-Key must be a UUID.",
                request_id,
                None,
            )
        })?;
        let payload = request
            .body_bytes
            .as_deref()
            .or_else(|| request.body.as_deref().map(str::as_bytes))
            .unwrap_or_default();
        Ok(Some(ClusterMutationIdentity {
            id: id.to_string(),
            member_id: connection.member_id.clone(),
            fingerprint: ClusterMutationIdentity::fingerprint(
                request.method.as_str(),
                &request.path,
                payload,
            ),
        }))
    }
}
