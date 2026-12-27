//! Shared helpers for the PostgreSQL integration suites (spec 550).

use ion_of_notes::auth::LoginInput;
use ion_of_notes::cluster::{ClusterEvent, ClusterWiring};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::Workspace;
use ion_of_notes::server::{
    ApiRequest, ApiResponse, Envelope, Method, RequestTransport, WorkspaceServer,
};
use ion_of_notes::store::PostgresStore;
use std::sync::Arc;
use std::time::Duration;

pub(crate) const TRUNCATE: &str = "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, \
collab_versions, accounts, sessions, email_tokens, email_verified, cluster_publications, \
cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, \
cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects, \
cluster_deferred_ownership_cleanups";

pub(crate) fn reset_database(url: &str) {
    let store = PostgresStore::open(url).expect("open migrations");
    drop(store);
    let mut client = postgres::Client::connect(url, postgres::NoTls).expect("postgres connect");
    client.batch_execute(TRUNCATE).expect("truncate");
}

pub(crate) fn access_event(node: &str, reason: &str) -> ClusterEvent {
    ClusterEvent::AccessChanged {
        node_id: node.into(),
        reason: reason.into(),
    }
}

pub(crate) fn login(server: &mut WorkspaceServer, email: &str, password: &str) -> String {
    let body = serde_json::to_string(&LoginInput {
        email: email.to_string(),
        password: password.to_string(),
    })
    .unwrap();
    let response = server.handle(
        &ApiRequest::new(Method::Post, "/api/v2/auth/login", Some(body))
            .with_header("ion-of-notes-version", "2026-11-08"),
    );
    assert_eq!(response.status, 200, "{}", response.body);
    let envelope: Envelope<ion_of_notes::auth::SessionResponse> =
        serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("session").token
}

pub(crate) fn v1(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body).with_header("authorization", format!("Bearer {token}"))
}

pub(crate) fn v2(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body)
        .with_header("authorization", format!("Bearer {token}"))
        .with_header("ion-of-notes-version", "2026-11-08")
}

pub(crate) fn response_data<T: serde::de::DeserializeOwned>(response: &ApiResponse) -> T {
    let envelope: Envelope<T> = serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("data")
}

pub(crate) fn apply_client_update(doc: &yrs::Doc, update: &[u8]) {
    use yrs::updates::decoder::Decode;
    use yrs::{Transact, Update};

    let mut txn = doc.transact_mut();
    txn.apply_update(Update::decode_v1(update).expect("decodable update"))
        .expect("apply update");
}

pub(crate) fn assert_same_state_vector(left: &[u8], right: &[u8], context: &str) {
    use yrs::StateVector;
    use yrs::updates::decoder::Decode;

    let entries = |bytes: &[u8]| {
        let vector = StateVector::decode_v1(bytes).expect("decodable state vector");
        let mut entries: Vec<_> = vector
            .iter()
            .map(|(client, clock)| (client.get(), *clock))
            .collect();
        entries.sort_unstable();
        entries
    };
    assert_eq!(entries(left), entries(right), "{context}");
}

pub(crate) fn build_named_node(
    postgres: &PostgresStore,
    workspace: &Workspace,
    collab: &CollabState,
    node_id: &str,
) -> WorkspaceServer {
    build_named_node_with_ttl(postgres, workspace, collab, node_id, None)
}

pub(crate) fn build_named_node_with_ttl(
    postgres: &PostgresStore,
    workspace: &Workspace,
    collab: &CollabState,
    node_id: &str,
    lease_ttl: Option<Duration>,
) -> WorkspaceServer {
    let mut adapters = postgres.shared_adapters();
    if let Some(ttl) = lease_ttl {
        adapters = adapters.with_lease_ttl(ttl);
    }
    let shared = Arc::new(adapters);
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace.clone(),
        collab.clone(),
        postgres.clone(),
        postgres.clone(),
        postgres.clone(),
    );
    server.use_cluster_document_store(postgres.clone());
    server.configure_rate_limits(1_000_000, 1_000_000, Duration::from_secs(60));
    server.attach_cluster(ClusterWiring::new(
        node_id,
        shared.clone(),
        shared.clone(),
        shared.clone(),
        shared,
    ));
    server
}
