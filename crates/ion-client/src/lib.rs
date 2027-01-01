//! Client side of the application.
//!
//! `Client<A>` is the only data access object the UI may use. It builds
//! `ApiRequest`s, checks status codes, and decodes JSON envelopes. Because it
//! is generic over `WorkspaceApi`, the same client works with the in-process
//! server and, later, a remote transport.

use ion_contract::{
    API_VERSION, AUTH_HEADER, ApiError, ApiRequest, CODE_MUTATION_RESPONSE_UNAVAILABLE, Envelope,
    IDEMPOTENCY_HEADER, ListResponse, Method, RequestTransport, VERSION_HEADER,
    new_idempotency_key, url_encode,
};
use ion_model::{
    BlockChildrenRequest, BlockDto, BlockInput, DataSource, DataSourceInput, Database,
    DatabaseInput, Page, PageDraft, PageProperty, PageSummary, PageVersion, SearchResult, View,
    ViewInput, ViewQueryInput, ViewQueryResult, Workspace, WorkspaceConfirmation,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum ClientError {
    Http(u16, String),
    Api(Box<ApiError>),
    Encode(String),
    Decode(String),
    NotFound(String),
    MissingToken,
    Realtime(String),
    /// The bounded pending mutation store is full; no uncertain identity was
    /// evicted to make room.
    PendingLimit {
        entries: usize,
        max_entries: usize,
        bytes: usize,
        max_bytes: usize,
    },
    /// The attachment-upload cache is full of uploads still protected by
    /// pending operations; new uploads apply backpressure instead of evicting.
    AttachmentCacheLimit {
        entries: usize,
        max_entries: usize,
    },
    /// The mutation committed but its original typed response is unavailable.
    CommittedWithoutResponse {
        mutation_id: String,
        workspace_revision: u64,
        collaboration_revision: u64,
        resource_kind: Option<String>,
        resource_id: Option<String>,
        committed_revision: Option<u64>,
    },
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::Http(status, body) => write!(f, "server returned {status}: {body}"),
            ClientError::Api(error) => write!(
                f,
                "server returned {} {}: {}",
                error.status, error.code, error.message
            ),
            ClientError::Encode(message) => write!(f, "could not encode request: {message}"),
            ClientError::Decode(message) => write!(f, "could not decode response: {message}"),
            ClientError::NotFound(id) => write!(f, "not found: {id}"),
            ClientError::MissingToken => write!(f, "v2 request requires a bearer token"),
            ClientError::Realtime(message) => write!(f, "real-time error: {message}"),
            ClientError::PendingLimit {
                entries,
                max_entries,
                bytes,
                max_bytes,
            } => write!(
                f,
                "pending mutation store is full ({entries}/{max_entries} entries, {bytes}/{max_bytes} bytes)"
            ),
            ClientError::AttachmentCacheLimit {
                entries,
                max_entries,
            } => write!(
                f,
                "attachment upload cache is full of protected uploads ({entries}/{max_entries})"
            ),
            ClientError::CommittedWithoutResponse {
                mutation_id,
                workspace_revision,
                resource_kind,
                resource_id,
                ..
            } => {
                if let (Some(kind), Some(id)) = (resource_kind, resource_id) {
                    write!(
                        f,
                        "mutation {mutation_id} committed at workspace revision {workspace_revision}, but its response is unavailable; recover {kind} {id}"
                    )
                } else {
                    write!(
                        f,
                        "mutation {mutation_id} committed at workspace revision {workspace_revision}, but its response is unavailable"
                    )
                }
            }
        }
    }
}

/// Serialize a request body, returning an explicit encode error instead of
/// sending an empty body (spec-021).
pub fn encode_body<T: Serialize>(value: &T) -> Result<String, ClientError> {
    serde_json::to_string(value).map_err(|e| ClientError::Encode(e.to_string()))
}

impl std::error::Error for ClientError {}

pub fn v2_response_error(status: u16, body: String) -> ClientError {
    match serde_json::from_str::<ApiError>(&body) {
        Ok(error) if status == 410 && error.code == CODE_MUTATION_RESPONSE_UNAVAILABLE => {
            let data = error.additional_data.as_ref();
            ClientError::CommittedWithoutResponse {
                mutation_id: data
                    .and_then(|value| value.get("mutation_id"))
                    .and_then(|value| value.as_str())
                    .unwrap_or_default()
                    .to_string(),
                workspace_revision: data
                    .and_then(|value| value.get("workspace_revision"))
                    .and_then(|value| value.as_u64())
                    .unwrap_or_default(),
                collaboration_revision: data
                    .and_then(|value| value.get("collaboration_revision"))
                    .and_then(|value| value.as_u64())
                    .unwrap_or_default(),
                resource_kind: data
                    .and_then(|value| value.get("resource_kind"))
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
                resource_id: data
                    .and_then(|value| value.get("resource_id"))
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
                committed_revision: data
                    .and_then(|value| value.get("committed_revision"))
                    .and_then(|value| value.as_u64()),
            }
        }
        Ok(error) => ClientError::Api(Box::new(error)),
        Err(_) => ClientError::Http(status, body),
    }
}

mod blocks;
mod databases;
mod e2ee;
mod pages;
mod pending;
mod retry;
mod templates;
mod views;

pub use pending::PendingMutationStats;
use pending::PendingMutations;
pub use retry::{RetryDecision, RetryPolicy};

pub struct Client<A> {
    api: A,
    token: Option<String>,
    /// Idempotency keys retained for pending/uncertain mutations so a user
    /// retry of the same intent reuses the original identity. The map key is
    /// a digest of method, URL, binary/text payload and session context so
    /// bodies are not retained as map keys (specs 0736 and 0739).
    pending_mutations: PendingMutations,
}

impl<A: RequestTransport> Client<A> {
    pub fn new(api: A) -> Self {
        Self {
            api,
            token: None,
            pending_mutations: PendingMutations::new(),
        }
    }

    /// Build a client that sends the v2 version and bearer headers.
    pub fn with_token(api: A, token: impl Into<String>) -> Self {
        Self {
            api,
            token: Some(token.into()),
            pending_mutations: PendingMutations::new(),
        }
    }

    pub fn into_inner(self) -> A {
        self.api
    }

    /// Borrow the transport (used by the desktop to start the remote worker).
    pub fn api(&self) -> &A {
        &self.api
    }

    /// Mutably borrow the transport.
    pub fn api_mut(&mut self) -> &mut A {
        &mut self.api
    }

    /// Configure explicit bounds for retained pending mutation identities.
    pub fn configure_pending_mutations(
        &mut self,
        max_entries: usize,
        max_bytes: usize,
        retention: Duration,
    ) {
        self.pending_mutations
            .configure(max_entries, max_bytes, retention);
    }

    /// Observable count, byte usage, age and activity of pending identities.
    pub fn pending_mutation_stats(&mut self) -> PendingMutationStats {
        self.pending_mutations.stats(std::time::Instant::now())
    }

    /// Bearer token attached to v2 requests, when present.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    fn mutation_fingerprint(request: &ApiRequest) -> [u8; 32] {
        let mut hasher = Sha256::new();
        let update = |hasher: &mut Sha256, bytes: &[u8]| {
            hasher.update((bytes.len() as u64).to_be_bytes());
            hasher.update(bytes);
        };
        update(&mut hasher, request.method.as_str().as_bytes());
        update(&mut hasher, request.path.as_bytes());
        let payload = request
            .body_bytes
            .as_deref()
            .or_else(|| request.body.as_deref().map(str::as_bytes))
            .unwrap_or_default();
        update(&mut hasher, payload);
        update(
            &mut hasher,
            request.header(AUTH_HEADER).unwrap_or_default().as_bytes(),
        );
        hasher.finalize().into()
    }

    fn base_v2_request(
        &self,
        method: Method,
        path: impl Into<String>,
        body: Option<String>,
    ) -> ApiRequest {
        // A local `NoAuthStore` server resolves the in-process owner without a
        // token. Remote and production clients still attach their bearer
        // token; the server decides whether one is required (spec-175).
        let mut request =
            ApiRequest::new(method, path, body).with_header(VERSION_HEADER, API_VERSION);
        if let Some(token) = &self.token {
            request = request.with_header(AUTH_HEADER, format!("Bearer {token}"));
        }
        request
    }

    fn attach_pending_identity(
        &mut self,
        request: &mut ApiRequest,
        slots: &[String],
        references: &[String],
    ) -> Result<(), ClientError> {
        if request.method == Method::Get {
            return Ok(());
        }
        let fingerprint = Self::mutation_fingerprint(request);
        let key = self.pending_mutations.key_for(
            fingerprint,
            slots,
            references,
            std::time::Instant::now(),
        )?;
        request.headers.insert(IDEMPOTENCY_HEADER.to_string(), key);
        Ok(())
    }

    pub fn v2_request(
        &mut self,
        method: Method,
        path: impl Into<String>,
        body: Option<String>,
    ) -> Result<ApiRequest, ClientError> {
        self.v2_request_with_slots(method, path, body, &[])
    }

    /// Build a v2 mutation with explicit operation slots used to supersede
    /// older uncertain intents only when they mutate the same logical field or
    /// resource state (spec 0752).
    pub fn v2_request_with_slots(
        &mut self,
        method: Method,
        path: impl Into<String>,
        body: Option<String>,
        slots: &[String],
    ) -> Result<ApiRequest, ClientError> {
        self.v2_request_with_metadata(method, path, body, slots, &[])
    }

    /// Build a v2 mutation with operation slots and external resource
    /// references retained by the pending entry (for example confirmed upload
    /// ids referenced by a pending comment creation).
    pub fn v2_request_with_metadata(
        &mut self,
        method: Method,
        path: impl Into<String>,
        body: Option<String>,
        slots: &[String],
        references: &[String],
    ) -> Result<ApiRequest, ClientError> {
        let mut request = self.base_v2_request(method, path, body);
        self.attach_pending_identity(&mut request, slots, references)?;
        Ok(request)
    }

    /// Build a v2 mutation with an explicit operation identity, used by
    /// composite client submissions whose operation id spans multiple steps.
    pub fn v2_request_with_idempotency_key(
        &mut self,
        method: Method,
        path: impl Into<String>,
        body: Option<String>,
        key: impl Into<String>,
    ) -> Result<ApiRequest, ClientError> {
        let mut request = self.base_v2_request(method, path, body);
        if method != Method::Get {
            request
                .headers
                .insert(IDEMPOTENCY_HEADER.to_string(), key.into());
        }
        Ok(request)
    }

    /// Build a v2 mutation whose identity covers raw binary payload bytes.
    pub fn v2_binary_request(
        &mut self,
        method: Method,
        path: impl Into<String>,
        body_bytes: &[u8],
    ) -> Result<ApiRequest, ClientError> {
        let mut request = self.base_v2_request(method, path, None);
        request.body_bytes = Some(body_bytes.to_vec());
        self.attach_pending_identity(&mut request, &[], &[])?;
        Ok(request)
    }

    fn finish_mutation_identity(&mut self, request: &ApiRequest, status: u16) {
        if request.method == Method::Get {
            return;
        }
        let keep = status == 410 || status == 429 || (500..=599).contains(&status);
        if keep {
            return;
        }
        let Some(key) = request.header(IDEMPOTENCY_HEADER) else {
            return;
        };
        let fingerprint = Self::mutation_fingerprint(request);
        self.pending_mutations.remove_matching(&fingerprint, key);
    }

    pub fn call<T: DeserializeOwned>(&mut self, mut request: ApiRequest) -> Result<T, ClientError> {
        if let Some(token) = &self.token {
            request = request.with_header(AUTH_HEADER, format!("Bearer {token}"));
        }
        let response = self.api.handle(&request);
        if response.status == 404 {
            return Err(ClientError::NotFound(response.body));
        }
        if !(200..300).contains(&response.status) {
            return Err(ClientError::Http(response.status, response.body));
        }
        let envelope: Envelope<T> =
            serde_json::from_str(&response.body).map_err(|e| ClientError::Decode(e.to_string()))?;
        match (envelope.data, envelope.error) {
            (Some(data), _) => Ok(data),
            (None, Some(message)) => Err(ClientError::Http(response.status, message)),
            (None, None) => Err(ClientError::Decode("response has no data".to_string())),
        }
    }

    fn call_v2_decoded<T: DeserializeOwned>(
        &mut self,
        request: &ApiRequest,
    ) -> Result<(T, bool), ClientError> {
        let response = self.api.handle(request);
        if !(200..300).contains(&response.status) {
            self.finish_mutation_identity(request, response.status);
            return Err(v2_response_error(response.status, response.body));
        }
        let envelope: Envelope<serde_json::Value> = serde_json::from_str(&response.body)
            .map_err(|error| ClientError::Decode(error.to_string()))?;
        match (envelope.data, envelope.error) {
            (Some(data), _) => {
                let replayed = data
                    .as_object()
                    .is_some_and(|object| object.contains_key("mutation_id"));
                let value = serde_json::from_value(data)
                    .map_err(|error| ClientError::Decode(error.to_string()))?;
                Ok((value, replayed))
            }
            // A 2xx response that cannot be interpreted leaves the operation
            // uncertain: preserve the identity so a retry cannot duplicate it.
            (None, Some(message)) => Err(ClientError::Http(response.status, message)),
            (None, None) => Err(ClientError::Decode("response has no data".to_string())),
        }
    }

    pub fn call_v2<T: DeserializeOwned>(&mut self, request: ApiRequest) -> Result<T, ClientError> {
        let (value, _) = self.call_v2_decoded(&request)?;
        self.complete_pending_mutation(&request);
        Ok(value)
    }

    /// Decode a v2 response and report whether the server replayed a stored
    /// historical mutation receipt instead of executing a fresh write. A
    /// replayed receipt keeps its pending intent open until the caller has
    /// refreshed the current projection (specs 0757 and 0764).
    pub fn call_v2_with_replay<T: DeserializeOwned>(
        &mut self,
        request: ApiRequest,
    ) -> Result<(T, bool), ClientError> {
        let (value, replayed) = self.call_v2_decoded(&request)?;
        if !replayed {
            self.complete_pending_mutation(&request);
        }
        Ok((value, replayed))
    }

    /// Reconcile a completed text mutation when an authoritative read proves
    /// the stage finished, without allocating a new pending identity.
    pub fn reconcile_pending_mutation(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&str>,
    ) -> bool {
        let request = self.base_v2_request(method, path, body.map(str::to_string));
        let fingerprint = Self::mutation_fingerprint(&request);
        self.pending_mutations.complete_existing(&fingerprint)
    }

    /// Reconcile a completed binary mutation (for example upload `/send`) when
    /// the authoritative upload status already shows it was received.
    pub fn reconcile_pending_binary_mutation(
        &mut self,
        method: Method,
        path: &str,
        bytes: &[u8],
    ) -> bool {
        let mut request = self.base_v2_request(method, path, None);
        request.body_bytes = Some(bytes.to_vec());
        let fingerprint = Self::mutation_fingerprint(&request);
        self.pending_mutations.complete_existing(&fingerprint)
    }

    pub fn has_pending_reference(&self, reference: &str) -> bool {
        self.pending_mutations.has_reference(reference)
    }

    /// Digest used to identify one built request with the pending store.
    pub fn request_fingerprint(&self, request: &ApiRequest) -> [u8; 32] {
        Self::mutation_fingerprint(request)
    }

    /// Reconcile a pending intent when its original request fingerprint was
    /// persisted by the caller (for example an upload stage across local file
    /// changes, spec 0758).
    pub fn reconcile_pending_fingerprint(&mut self, fingerprint: &[u8; 32]) -> bool {
        self.pending_mutations.complete_existing(fingerprint)
    }

    /// Mark one pending mutation intent complete once its typed result was
    /// consumed or reconciled (specs 0733, 0735, 0750 and 0753). Completion
    /// requires the request's effective key to match the stored pending entry;
    /// only the entry's explicit operation slots can supersede older intents.
    /// Supersede pending intents for every logical resource slot affected by
    /// one confirmed structural operation (for example a parent subtree
    /// trash/restore confirming child lifecycle slots, spec 0800).
    pub fn complete_pending_slots(&mut self, slots: &[String]) -> usize {
        self.pending_mutations.complete_slots(slots)
    }

    pub fn complete_pending_mutation(&mut self, request: &ApiRequest) {
        if request.method == Method::Get {
            return;
        }
        let Some(key) = request.header(IDEMPOTENCY_HEADER) else {
            return;
        };
        let fingerprint = Self::mutation_fingerprint(request);
        let slots = self
            .pending_mutations
            .slots_for(&fingerprint)
            .unwrap_or_default();
        self.pending_mutations
            .complete_with_slots(&fingerprint, key, &slots);
    }

    pub fn paged_path(path: &str, page_size: u16, cursor: Option<&str>) -> String {
        let separator = if path.contains('?') { '&' } else { '?' };
        let mut result = format!("{path}{separator}page_size={page_size}");
        if let Some(cursor) = cursor {
            result.push_str("&start_cursor=");
            result.push_str(&url_encode(cursor));
        }
        result
    }

    pub fn list_page_method_v2<T: DeserializeOwned>(
        &mut self,
        method: Method,
        path: &str,
        page_size: u16,
        cursor: Option<&str>,
    ) -> Result<ListResponse<T>, ClientError> {
        let request = self.v2_request(method, Self::paged_path(path, page_size, cursor), None)?;
        self.call_v2(request)
    }

    pub fn list_page_v2<T: DeserializeOwned>(
        &mut self,
        path: &str,
        page_size: u16,
        cursor: Option<&str>,
    ) -> Result<ListResponse<T>, ClientError> {
        self.list_page_method_v2(Method::Get, path, page_size, cursor)
    }

    pub fn collect_all_method_v2<T: DeserializeOwned>(
        &mut self,
        method: Method,
        path: &str,
        page_size: u16,
    ) -> Result<Vec<T>, ClientError> {
        let mut results = Vec::new();
        let mut cursor: Option<String> = None;
        let mut pages = 0usize;
        loop {
            let page: ListResponse<T> =
                self.list_page_method_v2(method, path, page_size, cursor.as_deref())?;
            results.extend(page.results);
            if !page.has_more {
                break;
            }
            cursor = page.next_cursor;
            if cursor.is_none() {
                return Err(ClientError::Decode(
                    "list said has_more but returned no cursor".to_string(),
                ));
            }
            pages += 1;
            if pages > 1000 {
                return Err(ClientError::Decode(
                    "pagination did not terminate".to_string(),
                ));
            }
        }
        Ok(results)
    }

    pub fn collect_all_v2<T: DeserializeOwned>(
        &mut self,
        path: &str,
        page_size: u16,
    ) -> Result<Vec<T>, ClientError> {
        self.collect_all_method_v2(Method::Get, path, page_size)
    }
}
