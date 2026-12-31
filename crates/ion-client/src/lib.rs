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
    ViewInput, ViewQueryInput, ViewQueryResult, Workspace,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum ClientError {
    Http(u16, String),
    Api(Box<ApiError>),
    Encode(String),
    Decode(String),
    NotFound(String),
    MissingToken,
    Realtime(String),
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
mod retry;
mod templates;
mod views;

pub use retry::{RetryDecision, RetryPolicy};

pub struct Client<A> {
    api: A,
    token: Option<String>,
    /// Idempotency keys retained for pending/uncertain mutations so a user
    /// retry of the same intent reuses the original identity (spec 0736).
    pending_mutations: std::collections::BTreeMap<String, String>,
}

impl<A: RequestTransport> Client<A> {
    pub fn new(api: A) -> Self {
        Self {
            api,
            token: None,
            pending_mutations: std::collections::BTreeMap::new(),
        }
    }

    /// Build a client that sends the v2 version and bearer headers.
    pub fn with_token(api: A, token: impl Into<String>) -> Self {
        Self {
            api,
            token: Some(token.into()),
            pending_mutations: std::collections::BTreeMap::new(),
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

    /// Bearer token attached to v2 requests, when present.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    fn mutation_fingerprint(method: Method, path: &str, body: Option<&str>) -> String {
        format!("{}|{}|{}", method.as_str(), path, body.unwrap_or_default())
    }

    pub fn v2_request(
        &mut self,
        method: Method,
        path: impl Into<String>,
        body: Option<String>,
    ) -> Result<ApiRequest, ClientError> {
        let path = path.into();
        // A local `NoAuthStore` server resolves the in-process owner without a
        // token. Remote and production clients still attach their bearer
        // token; the server decides whether one is required (spec-175).
        let mut request = ApiRequest::new(method, path.clone(), body.clone())
            .with_header(VERSION_HEADER, API_VERSION);
        if method != Method::Get {
            let fingerprint = Self::mutation_fingerprint(method, &path, body.as_deref());
            let key = self
                .pending_mutations
                .get(&fingerprint)
                .cloned()
                .unwrap_or_else(|| {
                    let key = new_idempotency_key();
                    self.pending_mutations.insert(fingerprint, key.clone());
                    key
                });
            request = request.with_header(IDEMPOTENCY_HEADER, key);
        }
        if let Some(token) = &self.token {
            request = request.with_header(AUTH_HEADER, format!("Bearer {token}"));
        }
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
        let fingerprint =
            Self::mutation_fingerprint(request.method, &request.path, request.body.as_deref());
        self.pending_mutations.remove(&fingerprint);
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

    pub fn call_v2<T: DeserializeOwned>(&mut self, request: ApiRequest) -> Result<T, ClientError> {
        let response = self.api.handle(&request);
        if !(200..300).contains(&response.status) {
            self.finish_mutation_identity(&request, response.status);
            return Err(v2_response_error(response.status, response.body));
        }
        let envelope: Envelope<T> = serde_json::from_str(&response.body)
            .map_err(|error| ClientError::Decode(error.to_string()))?;
        match (envelope.data, envelope.error) {
            (Some(data), _) => {
                self.complete_pending_mutation(&request);
                Ok(data)
            }
            // A 2xx response that cannot be interpreted leaves the operation
            // uncertain: preserve the identity so a retry cannot duplicate it.
            (None, Some(message)) => Err(ClientError::Http(response.status, message)),
            (None, None) => Err(ClientError::Decode("response has no data".to_string())),
        }
    }

    /// Mark one pending mutation intent complete once its typed result was
    /// consumed or reconciled (specs 0733 and 0735).
    pub fn complete_pending_mutation(&mut self, request: &ApiRequest) {
        if request.method == Method::Get {
            return;
        }
        let fingerprint =
            Self::mutation_fingerprint(request.method, &request.path, request.body.as_deref());
        self.pending_mutations.remove(&fingerprint);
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
