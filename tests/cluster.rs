//! Multi-node coordination and two-node integration harness (specs 401-407).

mod common;

use ion_of_notes::auth::{
    Account, AuthStore, LoginInput, MemoryAuthStore, SessionResponse, hash_password,
};
use ion_of_notes::client::Client;
use ion_of_notes::cluster::{
    ClusterDocument, ClusterEvent, ClusterEventBus, ClusterEventProgress, ClusterFailure,
    ClusterMutationOutcome, ClusterPublication, ClusterSubscriptionEvent, ClusterWiring,
    ContentStore, DatabaseBackend, DeploymentConfig, DeploymentError, DeploymentMode, EventPage,
    InMemoryContentStore, InMemoryEventBus, InMemoryRevisionCoordinator, InMemoryWorkerCoordinator,
    MediaBackend, RealtimeBackend, RevisionCoordinator, RuntimeDatabase, RuntimeFeatures,
    WorkerBackend, WorkerCoordinator, WorkspaceLease, deployment_from_env, resolve_runtime_backend,
    validate_deployment,
};
use ion_of_notes::collab::{Access, CollabState, MemberDraft, Role, Share};
use ion_of_notes::model::{Page, PageDraft, Workspace, now_iso};
use ion_of_notes::remote::{RemoteRest, login as remote_login};
use ion_of_notes::server::realtime::{Awareness, ServerMessage};
use ion_of_notes::server::web::router_with_server;
use ion_of_notes::server::{
    ApiRequest, ApiResponse, CollabTransport, Envelope, ListResponse, Method, RequestTransport,
    WorkspaceServer,
};
use ion_of_notes::store::{
    ClusterCrdtChanges, ClusterDocumentStore, ClusterRevisions, ClusterSnapshot, CollabStore,
    SnapshotStore, SqliteStore, WorkspaceStore,
};
use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

type StoredCrdtDocuments = BTreeMap<String, BTreeMap<String, Vec<u8>>>;

#[derive(Clone, Default)]
struct SharedStore {
    workspace: Arc<Mutex<Option<Workspace>>>,
    collab: Arc<Mutex<Option<CollabState>>>,
    fail_snapshots: Arc<AtomicBool>,
    fail_loads: Arc<AtomicBool>,
    publications: Arc<Mutex<BTreeMap<String, Vec<ClusterPublication>>>>,
    fail_acknowledgment: Arc<AtomicBool>,
    fail_after_commit: Arc<AtomicBool>,
    outcomes: Arc<Mutex<Vec<(String, ClusterMutationOutcome)>>>,
    crdt: Arc<Mutex<StoredCrdtDocuments>>,
    snapshot_loads: Arc<std::sync::atomic::AtomicUsize>,
    delta_loads: Arc<std::sync::atomic::AtomicUsize>,
    markers_enabled: bool,
    revision_epoch: Arc<std::sync::atomic::AtomicU64>,
    #[allow(clippy::type_complexity)]
    after_snapshot_hook: Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>,
}

impl SharedStore {
    fn run_snapshot_hook(&self) {
        if let Some(hook) = self.after_snapshot_hook.lock().unwrap().take() {
            hook();
        }
    }
}

impl SharedStore {
    fn new(workspace: Workspace, collab: CollabState) -> Self {
        Self {
            workspace: Arc::new(Mutex::new(Some(workspace))),
            collab: Arc::new(Mutex::new(Some(collab))),
            markers_enabled: true,
            ..Self::default()
        }
    }

    fn page_markers(workspace: &Workspace) -> Vec<ion_of_notes::store::ClusterPageMarker> {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        workspace
            .pages
            .iter()
            .enumerate()
            .map(|(position, page)| {
                let mut hasher = DefaultHasher::new();
                page.id.hash(&mut hasher);
                position.hash(&mut hasher);
                let json = serde_json::to_string(page).unwrap_or_default();
                json.hash(&mut hasher);
                ion_of_notes::store::ClusterPageMarker {
                    page_id: page.id.clone(),
                    marker: format!("{:x}", hasher.finish()),
                }
            })
            .collect()
    }
}

impl SharedStore {
    fn bump_revision_epoch(&self) {
        self.revision_epoch.fetch_add(1, Ordering::SeqCst);
    }
}

impl WorkspaceStore for SharedStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        *self
            .workspace
            .lock()
            .map_err(|_| io::Error::other("shared workspace poisoned"))? = Some(workspace.clone());
        self.bump_revision_epoch();
        Ok(())
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        Ok(self
            .workspace
            .lock()
            .map_err(|_| io::Error::other("shared workspace poisoned"))?
            .clone())
    }
}

impl CollabStore for SharedStore {
    fn persist(&self, state: &CollabState) -> io::Result<()> {
        *self
            .collab
            .lock()
            .map_err(|_| io::Error::other("shared collab poisoned"))? = Some(state.clone());
        self.bump_revision_epoch();
        Ok(())
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        Ok(self
            .collab
            .lock()
            .map_err(|_| io::Error::other("shared collab poisoned"))?
            .clone())
    }
}

impl SnapshotStore for SharedStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        if self.fail_snapshots.load(Ordering::SeqCst) {
            return Err(io::Error::other("simulated atomic snapshot failure"));
        }
        let mut stored_workspace = self.workspace.lock().unwrap();
        let mut stored_collab = self.collab.lock().unwrap();
        *stored_workspace = Some(workspace.clone());
        *stored_collab = Some(collab.clone());
        drop(stored_workspace);
        drop(stored_collab);
        self.bump_revision_epoch();
        Ok(())
    }
}

impl ClusterDocumentStore for SharedStore {
    fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        if self.fail_loads.load(Ordering::SeqCst) {
            return Err(io::Error::other("simulated shared snapshot load failure"));
        }
        self.snapshot_loads.fetch_add(1, Ordering::SeqCst);
        let workspace = self
            .workspace
            .lock()
            .map_err(|_| io::Error::other("shared workspace poisoned"))?
            .clone();
        let collaboration = self
            .collab
            .lock()
            .map_err(|_| io::Error::other("shared collab poisoned"))?
            .clone();
        let snapshot = workspace
            .zip(collaboration)
            .map(|(workspace, collaboration)| ClusterSnapshot {
                workspace,
                collaboration,
            });
        // Legacy separate snapshot read: a caller that fetches revisions in a
        // later call can observe commits made while this hook runs (spec 524).
        self.run_snapshot_hook();
        Ok(snapshot)
    }

    fn load_cluster_projection(
        &self,
    ) -> io::Result<Option<ion_of_notes::store::ClusterProjectionSnapshot>> {
        if self.fail_loads.load(Ordering::SeqCst) {
            return Err(io::Error::other("simulated shared projection load failure"));
        }
        self.snapshot_loads.fetch_add(1, Ordering::SeqCst);
        let workspace = self
            .workspace
            .lock()
            .map_err(|_| io::Error::other("shared workspace poisoned"))?
            .clone();
        let collaboration = self
            .collab
            .lock()
            .map_err(|_| io::Error::other("shared collab poisoned"))?
            .clone();
        let workspace_version = workspace.as_ref().map(|workspace| workspace.version);
        let collaboration_version = collaboration.as_ref().map(|collab| collab.version);
        let epoch = self.revision_epoch.load(Ordering::SeqCst);
        let projection = match (
            workspace,
            collaboration,
            workspace_version,
            collaboration_version,
        ) {
            (
                Some(workspace),
                Some(collaboration),
                Some(workspace_revision),
                Some(collaboration_revision),
            ) => {
                let page_markers = if self.markers_enabled {
                    Self::page_markers(&workspace)
                } else {
                    Vec::new()
                };
                Some(ion_of_notes::store::ClusterProjectionSnapshot {
                    snapshot: ClusterSnapshot {
                        workspace,
                        collaboration,
                    },
                    revisions: ClusterRevisions {
                        workspace: workspace_revision,
                        collaboration: collaboration_revision,
                        workspace_marker: format!("shared:{epoch}"),
                        collaboration_marker: format!("shared:{epoch}"),
                    },
                    page_markers,
                })
            }
            _ => None,
        };
        // A concurrent commit occurring after this snapshot+marker read is
        // visible to the next revision check and forces a fresh coherent load.
        self.run_snapshot_hook();
        Ok(projection)
    }

    fn load_cluster_projection_delta(
        &self,
        previous: &ClusterRevisions,
        known_page_markers: &[ion_of_notes::store::ClusterPageMarker],
    ) -> io::Result<Option<ion_of_notes::store::ClusterProjectionDelta>> {
        if !self.markers_enabled {
            return Ok(None);
        }
        let workspace = self
            .workspace
            .lock()
            .map_err(|_| io::Error::other("shared workspace poisoned"))?
            .clone();
        let collaboration = self
            .collab
            .lock()
            .map_err(|_| io::Error::other("shared collab poisoned"))?
            .clone();
        let revisions = {
            let epoch = self.revision_epoch.load(Ordering::SeqCst);
            workspace
                .as_ref()
                .zip(collaboration.as_ref())
                .map(|(workspace, collaboration)| ClusterRevisions {
                    workspace: workspace.version,
                    collaboration: collaboration.version,
                    workspace_marker: format!("shared:{epoch}"),
                    collaboration_marker: format!("shared:{epoch}"),
                })
        };
        let (Some(workspace), Some(collaboration), Some(revisions)) =
            (workspace, collaboration, revisions)
        else {
            return Ok(None);
        };
        let current = Self::page_markers(&workspace);
        let current_map: BTreeMap<&str, &str> = current
            .iter()
            .map(|marker| (marker.page_id.as_str(), marker.marker.as_str()))
            .collect();
        let known: BTreeMap<&str, &str> = known_page_markers
            .iter()
            .map(|marker| (marker.page_id.as_str(), marker.marker.as_str()))
            .collect();
        let mut changed_pages = Vec::new();
        let page_order: Vec<String> = workspace.pages.iter().map(|page| page.id.clone()).collect();
        for (position, page) in workspace.pages.iter().enumerate() {
            let marker = current
                .get(position)
                .map(|marker| marker.marker.clone())
                .unwrap_or_default();
            let changed = known
                .get(page.id.as_str())
                .is_none_or(|seen| *seen != marker.as_str());
            if changed {
                changed_pages.push(ion_of_notes::store::ClusterPageSnapshot {
                    page: page.clone(),
                    marker,
                });
            }
        }
        let mut removed_pages: Vec<String> = known
            .keys()
            .filter(|id| !current_map.contains_key(**id))
            .map(|id| (*id).to_string())
            .collect();
        removed_pages.sort();
        let mut head = workspace.clone();
        head.pages.clear();
        self.delta_loads.fetch_add(1, Ordering::SeqCst);
        Ok(Some(ion_of_notes::store::ClusterProjectionDelta {
            workspace_head: head,
            page_order,
            changed_pages,
            removed_pages,
            collaboration: (revisions.collaboration != previous.collaboration
                || revisions.collaboration_marker != previous.collaboration_marker)
                .then_some(collaboration),
            revisions,
        }))
    }

    fn persist_cluster_documents_fenced_scoped_revisions(
        &self,
        _context: &ion_of_notes::cluster::ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        record: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        _scope: &ion_of_notes::cluster::ClusterWriteScope,
    ) -> io::Result<Option<ClusterRevisions>> {
        self.persist_cluster_documents(workspace_id, workspace, collab, record, outcome, crdt)?;
        self.cluster_revisions()
    }

    fn cluster_revisions(&self) -> io::Result<Option<ClusterRevisions>> {
        let workspace = self
            .workspace
            .lock()
            .map_err(|_| io::Error::other("shared workspace poisoned"))?
            .as_ref()
            .map(|workspace| workspace.version);
        let collaboration = self
            .collab
            .lock()
            .map_err(|_| io::Error::other("shared collab poisoned"))?
            .as_ref()
            .map(|collab| collab.version);
        let epoch = self.revision_epoch.load(Ordering::SeqCst);
        Ok(workspace
            .zip(collaboration)
            .map(|(workspace, collaboration)| ClusterRevisions {
                workspace,
                collaboration,
                workspace_marker: format!("shared:{epoch}"),
                collaboration_marker: format!("shared:{epoch}"),
            }))
    }

    fn persist_cluster_documents(
        &self,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        record: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        if self.fail_snapshots.load(Ordering::SeqCst) {
            return Err(io::Error::other("simulated atomic snapshot failure"));
        }
        let mut stored_workspace = self.workspace.lock().unwrap();
        let mut stored_collab = self.collab.lock().unwrap();
        let mut publications = self.publications.lock().unwrap();
        let mut outcomes = self.outcomes.lock().unwrap();
        let mut stored_crdt = self.crdt.lock().unwrap();
        if let Some(outcome) = outcome {
            if outcomes.iter().any(|(workspace, previous)| {
                workspace == workspace_id
                    && previous.identity.member_id == outcome.identity.member_id
                    && previous.identity.id == outcome.identity.id
            }) {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "duplicate mutation identity",
                ));
            }
            outcomes.push((workspace_id.to_string(), outcome.clone()));
        }
        if let Some(workspace) = workspace {
            *stored_workspace = Some(workspace.clone());
            if let Some(pages) = stored_crdt.get_mut(workspace_id) {
                pages.retain(|page_id, _| workspace.page(page_id).is_some());
            }
        }
        *stored_collab = Some(collab.clone());
        let pages = stored_crdt.entry(workspace_id.to_string()).or_default();
        for page_id in &crdt.removed {
            pages.remove(page_id);
        }
        for (page_id, update) in &crdt.documents {
            pages.insert(page_id.clone(), update.clone());
        }
        publications
            .entry(workspace_id.into())
            .or_default()
            .push(record.clone());
        self.bump_revision_epoch();
        if self.fail_after_commit.swap(false, Ordering::SeqCst) {
            return Err(io::Error::other(
                "simulated lost transaction acknowledgment",
            ));
        }
        Ok(())
    }

    fn cluster_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        id: &str,
    ) -> io::Result<Option<ClusterMutationOutcome>> {
        Ok(self
            .outcomes
            .lock()
            .unwrap()
            .iter()
            .find_map(|(workspace, outcome)| {
                (workspace == workspace_id
                    && outcome.identity.member_id == member_id
                    && outcome.identity.id == id)
                    .then(|| outcome.clone())
            }))
    }

    fn pending_cluster_publications(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> io::Result<Vec<ClusterPublication>> {
        Ok(self
            .publications
            .lock()
            .unwrap()
            .get(workspace_id)
            .into_iter()
            .flatten()
            .take(limit)
            .cloned()
            .collect())
    }

    fn acknowledge_cluster_publication(&self, workspace_id: &str, id: &str) -> io::Result<()> {
        if self.fail_acknowledgment.load(Ordering::SeqCst) {
            return Err(io::Error::other(
                "simulated publication acknowledgment failure",
            ));
        }
        if let Some(records) = self.publications.lock().unwrap().get_mut(workspace_id) {
            records.retain(|record| record.id != id);
        }
        Ok(())
    }

    fn load_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<Vec<u8>>> {
        Ok(self
            .crdt
            .lock()
            .unwrap()
            .get(workspace_id)
            .and_then(|pages| pages.get(page_id))
            .cloned())
    }

    fn persist_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        if self.fail_snapshots.load(Ordering::SeqCst) {
            return Err(io::Error::other("simulated atomic snapshot failure"));
        }
        self.crdt
            .lock()
            .unwrap()
            .entry(workspace_id.to_string())
            .or_default()
            .insert(page_id.to_string(), update.to_vec());
        Ok(())
    }

    fn cluster_crdt_documents(&self, workspace_id: &str) -> io::Result<Vec<(String, Vec<u8>)>> {
        Ok(self
            .crdt
            .lock()
            .unwrap()
            .get(workspace_id)
            .map(|pages| {
                pages
                    .iter()
                    .map(|(page_id, update)| (page_id.clone(), update.clone()))
                    .collect()
            })
            .unwrap_or_default())
    }
}

fn seeded_auth(collab: &CollabState) -> MemoryAuthStore {
    let store = MemoryAuthStore::default();
    for (id, email, password) in [
        ("m-owner", "owner@workspace.local", "cluster-secret"),
        ("m-guest-1", "alex@workspace.local", "guest-secret"),
    ] {
        store
            .upsert_account(&Account {
                id: format!("account-{id}"),
                member_id: id.to_string(),
                email: email.to_string(),
                password_hash: hash_password(password).unwrap(),
                created_at: now_iso(),
            })
            .unwrap();
    }
    let _ = collab;
    store
}

fn login(server: &mut WorkspaceServer, email: &str, password: &str) -> String {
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
    let envelope: Envelope<SessionResponse> = serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("session").token
}

fn v1(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body).with_header("authorization", format!("Bearer {token}"))
}

fn v2(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body)
        .with_header("authorization", format!("Bearer {token}"))
        .with_header("ion-of-notes-version", "2026-11-08")
}

fn response_data<T: serde::de::DeserializeOwned>(response: &ApiResponse) -> T {
    let envelope: Envelope<T> = serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("data")
}

struct ClusterFixture {
    store: SharedStore,
    auth: MemoryAuthStore,
    revision: Arc<InMemoryRevisionCoordinator>,
    content: Arc<InMemoryContentStore>,
    events: Arc<InMemoryEventBus>,
    workers: Arc<InMemoryWorkerCoordinator>,
    workspace: Workspace,
    collab: CollabState,
}

impl ClusterFixture {
    fn new() -> Self {
        let workspace = Workspace::seed("cluster workspace");
        let collab = CollabState::new();
        let store = SharedStore::new(workspace.clone(), collab.clone());
        let auth = seeded_auth(&collab);
        Self {
            store,
            auth,
            revision: Arc::new(InMemoryRevisionCoordinator::new()),
            content: Arc::new(InMemoryContentStore::default()),
            events: Arc::new(InMemoryEventBus::new(512)),
            workers: Arc::new(InMemoryWorkerCoordinator::new()),
            workspace,
            collab,
        }
    }

    fn node(&self, node_id: &str) -> WorkspaceServer {
        self.node_with_events(node_id, self.events.clone())
    }

    fn node_with_events(&self, node_id: &str, events: Arc<dyn ClusterEventBus>) -> WorkspaceServer {
        self.node_with_adapters(node_id, events, self.revision.clone())
    }

    fn node_with_adapters(
        &self,
        node_id: &str,
        events: Arc<dyn ClusterEventBus>,
        revision: Arc<dyn RevisionCoordinator>,
    ) -> WorkspaceServer {
        self.node_with_store(node_id, events, revision, self.store.clone())
    }

    fn node_with_store<S>(
        &self,
        node_id: &str,
        events: Arc<dyn ClusterEventBus>,
        revision: Arc<dyn RevisionCoordinator>,
        store: S,
    ) -> WorkspaceServer
    where
        S: ClusterDocumentStore + WorkspaceStore + CollabStore + Clone + 'static,
    {
        let mut server = WorkspaceServer::with_stores_and_auth(
            self.workspace.clone(),
            self.collab.clone(),
            store.clone(),
            store.clone(),
            self.auth.clone(),
        );
        server.use_cluster_document_store(store);
        server.configure_rate_limits(1_000_000, 1_000_000, Duration::from_secs(60));
        server.attach_cluster(ClusterWiring::new(
            node_id,
            revision,
            self.content.clone(),
            events,
            self.workers.clone(),
        ));
        server
    }
}

#[derive(Default)]
struct GateState {
    claim_entered: bool,
    release_claim: bool,
}

struct GatedWorkerCoordinator {
    inner: InMemoryWorkerCoordinator,
    gate: Arc<(Mutex<GateState>, std::sync::Condvar)>,
}

impl GatedWorkerCoordinator {
    fn new(gate: Arc<(Mutex<GateState>, std::sync::Condvar)>) -> Self {
        Self {
            inner: InMemoryWorkerCoordinator::new(),
            gate,
        }
    }
}

impl WorkerCoordinator for GatedWorkerCoordinator {
    fn claim(
        &self,
        job_id: &str,
        owner: &str,
        now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<ion_of_notes::cluster::JobLease>> {
        let (lock, condvar) = &*self.gate;
        let mut state = lock.lock().unwrap();
        state.claim_entered = true;
        condvar.notify_all();
        while !state.release_claim {
            state = condvar.wait(state).unwrap();
        }
        drop(state);
        self.inner.claim(job_id, owner, now_ms, ttl_ms)
    }

    fn renew(
        &self,
        lease: &ion_of_notes::cluster::JobLease,
        now_ms: u64,
        ttl_ms: u64,
    ) -> io::Result<Option<ion_of_notes::cluster::JobLease>> {
        self.inner.renew(lease, now_ms, ttl_ms)
    }

    fn release(&self, lease: &ion_of_notes::cluster::JobLease) -> io::Result<()> {
        self.inner.release(lease)
    }

    fn owner(&self, job_id: &str, now_ms: u64) -> io::Result<Option<String>> {
        self.inner.owner(job_id, now_ms)
    }
}

#[test]
fn worker_lease_coordination_does_not_hold_server_mutex() {
    let fixture = ClusterFixture::new();
    let gate = Arc::new((Mutex::new(GateState::default()), std::sync::Condvar::new()));
    let workers: Arc<dyn WorkerCoordinator> = Arc::new(GatedWorkerCoordinator::new(gate.clone()));
    let mut server = WorkspaceServer::with_stores_and_auth(
        fixture.workspace.clone(),
        fixture.collab.clone(),
        fixture.store.clone(),
        fixture.store.clone(),
        fixture.auth.clone(),
    );
    server.use_cluster_document_store(fixture.store.clone());
    server.configure_rate_limits(1_000_000, 1_000_000, Duration::from_secs(60));
    server.attach_cluster(ClusterWiring::new(
        "node-a",
        fixture.revision.clone(),
        fixture.content.clone(),
        fixture.events.clone(),
        workers,
    ));
    let shared = Arc::new(Mutex::new(server));
    let wiring = {
        let guard = shared.lock().unwrap();
        guard.cluster_wiring().expect("cluster wiring")
    };
    let claim_thread = std::thread::spawn(move || wiring.claim_worker("webhooks:ws", 100, 500));
    {
        let (lock, condvar) = &*gate;
        let mut state = lock.lock().unwrap();
        while !state.claim_entered {
            state = condvar.wait(state).unwrap();
        }
    }
    // Worker lease coordination is blocked, yet the shared server mutex stays
    // available to unrelated requests.
    let guard = shared
        .try_lock()
        .expect("server mutex must remain available during worker lease claim");
    assert_eq!(guard.workspace.settings.id, fixture.workspace.settings.id);
    drop(guard);
    {
        let (lock, condvar) = &*gate;
        let mut state = lock.lock().unwrap();
        state.release_claim = true;
        condvar.notify_all();
    }
    let lease = claim_thread.join().unwrap().unwrap().expect("worker lease");
    assert_eq!(lease.owner, "node-a");
    let wiring = {
        let guard = shared.lock().unwrap();
        guard.cluster_wiring().expect("cluster wiring")
    };
    wiring.release_worker(&lease).unwrap();
    assert!(wiring.renew_worker(&lease, 200, 500).unwrap().is_none());
}

#[derive(Default)]
struct ToggleRevisionCoordinator {
    inner: InMemoryRevisionCoordinator,
    fail_acquire: AtomicBool,
    fail_commit: AtomicBool,
}

impl RevisionCoordinator for ToggleRevisionCoordinator {
    fn acquire(
        &self,
        workspace: &str,
        node: &str,
        timeout: Duration,
    ) -> io::Result<WorkspaceLease> {
        if self.fail_acquire.load(Ordering::SeqCst) {
            return Err(io::Error::other("simulated lease outage"));
        }
        self.inner.acquire(workspace, node, timeout)
    }

    fn revision(&self, workspace: &str) -> io::Result<u64> {
        self.inner.revision(workspace)
    }

    fn commit(&self, workspace: &str, node: &str, revision: u64) -> io::Result<u64> {
        if self.fail_commit.load(Ordering::SeqCst) {
            return Err(io::Error::other("simulated revision mirror outage"));
        }
        self.inner.commit(workspace, node, revision)
    }
}

struct ToggleEventBus {
    inner: InMemoryEventBus,
    publish_budget: Mutex<Option<usize>>,
    fail_resume: std::sync::atomic::AtomicBool,
    fail_publish: std::sync::atomic::AtomicBool,
    force_reset: std::sync::atomic::AtomicBool,
}

impl ToggleEventBus {
    fn new() -> Self {
        Self {
            inner: InMemoryEventBus::new(64),
            publish_budget: Mutex::new(None),
            fail_resume: std::sync::atomic::AtomicBool::new(false),
            fail_publish: std::sync::atomic::AtomicBool::new(false),
            force_reset: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn set_fail_resume(&self, value: bool) {
        self.fail_resume
            .store(value, std::sync::atomic::Ordering::SeqCst);
    }

    fn set_fail_publish(&self, value: bool) {
        self.fail_publish
            .store(value, std::sync::atomic::Ordering::SeqCst);
    }

    fn set_force_reset(&self, value: bool) {
        self.force_reset
            .store(value, std::sync::atomic::Ordering::SeqCst);
    }

    fn allow_publish(&self) -> io::Result<()> {
        if self.fail_publish.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(io::Error::other("simulated event bus publish outage"));
        }
        if let Some(remaining) = self.publish_budget.lock().unwrap().as_mut() {
            *remaining = remaining
                .checked_sub(1)
                .ok_or_else(|| io::Error::other("simulated event bus publish outage"))?;
        }
        Ok(())
    }
}

impl ClusterEventBus for ToggleEventBus {
    fn publish(&self, workspace_id: &str, event: ClusterEvent) -> io::Result<u64> {
        self.allow_publish()?;
        self.inner.publish(workspace_id, event)
    }

    fn publish_record(&self, workspace_id: &str, record: &ClusterPublication) -> io::Result<u64> {
        self.allow_publish()?;
        self.inner.publish_record(workspace_id, record)
    }

    fn resume(&self, workspace_id: &str, since: u64, limit: usize) -> io::Result<EventPage> {
        if self.fail_resume.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(io::Error::other("simulated event bus resume outage"));
        }
        if self.force_reset.load(std::sync::atomic::Ordering::SeqCst) {
            let latest_seq = self.inner.latest_seq(workspace_id)?;
            return Ok(EventPage {
                events: Vec::new(),
                earliest_seq: latest_seq + 1,
                latest_seq,
                reset_required: true,
            });
        }
        self.inner.resume(workspace_id, since, limit)
    }

    fn latest_seq(&self, workspace_id: &str) -> io::Result<u64> {
        self.inner.latest_seq(workspace_id)
    }

    fn subscribe(
        &self,
        workspace_id: &str,
    ) -> io::Result<tokio::sync::broadcast::Receiver<ClusterSubscriptionEvent>> {
        self.inner.subscribe(workspace_id)
    }
}

#[test]
fn clustered_requests_reuse_coherent_projection_until_revisions_change() {
    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let token = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let after_login = fixture.store.snapshot_loads.load(Ordering::SeqCst);

    // Repeated reads and writes on one node reuse the coherent projection.
    for _ in 0..3 {
        assert_eq!(
            node_a
                .handle(&v1(&token, Method::Get, "/api/pages", None))
                .status,
            200
        );
    }
    assert_eq!(
        fixture.store.snapshot_loads.load(Ordering::SeqCst),
        after_login
    );

    let page_id = "p-start".to_string();
    for index in 0..3 {
        let read = node_a.handle(&v1(
            &token,
            Method::Get,
            &format!("/api/pages/{page_id}"),
            None,
        ));
        assert_eq!(read.status, 200);
        let mut page: Page = response_data(&read);
        page.title = format!("Local reuse {index}");
        let patch = node_a.handle(&v1(
            &token,
            Method::Patch,
            &format!("/api/pages/{page_id}"),
            Some(serde_json::to_string(&page).unwrap()),
        ));
        assert_eq!(patch.status, 200, "{}", patch.body);
    }
    assert_eq!(
        fixture.store.snapshot_loads.load(Ordering::SeqCst),
        after_login,
        "same-node reads/writes must not reload the full snapshot"
    );

    // Another node loads the authoritative state once, then also reuses it.
    let before_b = fixture.store.snapshot_loads.load(Ordering::SeqCst);
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    assert_eq!(
        fixture.store.snapshot_loads.load(Ordering::SeqCst),
        before_b + 1
    );
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    assert_eq!(
        fixture.store.snapshot_loads.load(Ordering::SeqCst),
        before_b + 1
    );

    // Node B changes a page; node A must detect the revision change once and
    // observe the authoritative title, then reuse that projection.
    let read = node_b.handle(&v1(
        &token,
        Method::Get,
        &format!("/api/pages/{page_id}"),
        None,
    ));
    assert_eq!(read.status, 200);
    let mut page: Page = response_data(&read);
    page.title = "Changed on node B".into();
    let patch = node_b.handle(&v1(
        &token,
        Method::Patch,
        &format!("/api/pages/{page_id}"),
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(patch.status, 200, "{}", patch.body);
    let before_a_reconcile = fixture.store.snapshot_loads.load(Ordering::SeqCst);
    let before_a_delta = fixture.store.delta_loads.load(Ordering::SeqCst);
    let read_a = node_a.handle(&v1(
        &token,
        Method::Get,
        &format!("/api/pages/{page_id}"),
        None,
    ));
    assert_eq!(read_a.status, 200);
    let page_a: Page = response_data(&read_a);
    assert_eq!(page_a.title, "Changed on node B");
    assert_eq!(
        fixture.store.snapshot_loads.load(Ordering::SeqCst),
        before_a_reconcile,
        "revision change must load only the changed page delta"
    );
    assert_eq!(
        fixture.store.delta_loads.load(Ordering::SeqCst),
        before_a_delta + 1
    );
    let read_a_again = node_a.handle(&v1(
        &token,
        Method::Get,
        &format!("/api/pages/{page_id}"),
        None,
    ));
    assert_eq!(
        response_data::<Page>(&read_a_again).title,
        "Changed on node B"
    );
    assert_eq!(
        fixture.store.snapshot_loads.load(Ordering::SeqCst),
        before_a_reconcile,
        "reconciled projection must be reused"
    );
    assert_eq!(
        fixture.store.delta_loads.load(Ordering::SeqCst),
        before_a_delta + 1
    );
}

#[test]
fn markerless_adapter_falls_back_to_whole_snapshot() {
    let mut fixture = ClusterFixture::new();
    fixture.store.markers_enabled = false;
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let token = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    let page_id = "p-start";
    let read = node_b.handle(&v1(
        &token,
        Method::Get,
        &format!("/api/pages/{page_id}"),
        None,
    ));
    let mut page: Page = response_data(&read);
    page.title = "Markerless peer change".into();
    assert_eq!(
        node_b
            .handle(&v1(
                &token,
                Method::Patch,
                &format!("/api/pages/{page_id}"),
                Some(serde_json::to_string(&page).unwrap()),
            ))
            .status,
        200
    );
    let before = fixture.store.snapshot_loads.load(Ordering::SeqCst);
    let read_a = node_a.handle(&v1(
        &token,
        Method::Get,
        &format!("/api/pages/{page_id}"),
        None,
    ));
    assert_eq!(read_a.status, 200);
    assert_eq!(
        response_data::<Page>(&read_a).title,
        "Markerless peer change"
    );
    assert_eq!(
        fixture.store.snapshot_loads.load(Ordering::SeqCst),
        before + 1,
        "adapter opting out of markers must use coherent snapshot fallback"
    );
    assert_eq!(fixture.store.delta_loads.load(Ordering::SeqCst), 0);
}

#[test]
fn concurrent_collaboration_commit_is_not_lost_to_stale_cached_projection() {
    let fixture = ClusterFixture::new();
    let mut login_node = fixture.node("login-node");
    let token = login(&mut login_node, "owner@workspace.local", "cluster-secret");
    let mut node_a = fixture.node("node-a");
    let collab_store = fixture.store.collab.clone();
    let epoch = fixture.store.revision_epoch.clone();
    // A peer commits a collaboration mutation while node A's snapshot load is
    // in flight. The mutation is applied after the coherent snapshot+marker
    // pair was captured, so node A must not cache the newer marker against the
    // older snapshot (spec 524).
    *fixture.store.after_snapshot_hook.lock().unwrap() = Some(Box::new(move || {
        let mut guard = collab_store.lock().unwrap();
        guard.as_mut().unwrap().invite(MemberDraft {
            name: "Second Peer".into(),
            email: "second@workspace.local".into(),
            role: Role::Guest,
        });
        epoch.fetch_add(1, Ordering::SeqCst);
    }));
    let first = node_a.handle(&v1(&token, Method::Get, "/api/pages", None));
    assert_eq!(first.status, 200, "{}", first.body);

    let mut page = fixture.workspace.page("p-home").unwrap().clone();
    page.title = "Unrelated write after peer membership commit".into();
    let write = node_a.handle(&v1(
        &token,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(write.status, 200, "{}", write.body);
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert!(
        stored
            .members
            .iter()
            .any(|member| member.email == "second@workspace.local"),
        "unrelated write overwrote an acknowledged membership mutation"
    );
    assert!(
        node_a
            .collab
            .members
            .iter()
            .any(|member| member.email == "second@workspace.local"),
        "node A must observe the peer membership before persisting"
    );
}

#[test]
fn collaboration_mutations_advance_generation_and_reject_stale_overwrites() {
    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let token = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    // Both nodes establish a current projection before the collaboration write.
    assert_eq!(
        node_a
            .handle(&v2(&token, Method::Get, "/api/v2/members", None))
            .status,
        200
    );
    assert_eq!(
        node_b
            .handle(&v2(&token, Method::Get, "/api/v2/members", None))
            .status,
        200
    );
    let before = fixture
        .store
        .collab
        .lock()
        .unwrap()
        .clone()
        .unwrap()
        .version;
    let invited = node_b.handle(&v2(
        &token,
        Method::Post,
        "/api/v2/members",
        Some(
            serde_json::to_string(&MemberDraft {
                name: "Generation Peer".into(),
                email: "generation@workspace.local".into(),
                role: Role::Guest,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(invited.status, 201, "{}", invited.body);
    let after_invite = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert_eq!(
        after_invite.version,
        before + 1,
        "membership mutation must advance the authoritative collaboration generation"
    );
    assert!(
        after_invite
            .members
            .iter()
            .any(|member| member.email == "generation@workspace.local")
    );

    // Node A still holds its older projection; its next unrelated write must
    // reload first and preserve the acknowledged member.
    let mut page = fixture.workspace.page("p-home").unwrap().clone();
    page.title = "Write after membership generation".into();
    let write = node_a.handle(&v1(
        &token,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(write.status, 200, "{}", write.body);
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert!(
        stored
            .members
            .iter()
            .any(|member| member.email == "generation@workspace.local"),
        "stale projection overwrote the newer membership generation"
    );
    assert!(stored.version > after_invite.version);

    // Even an idempotent-looking share write advances the generation so the
    // read snapshot cache and transactional revision fence cannot reuse the
    // older revision.
    let share = Share {
        page_id: "p-home".into(),
        subject: "m-guest-1".into(),
        access: Access::Edit,
    };
    let first = node_b.handle(&v2(
        &token,
        Method::Put,
        "/api/v2/shares",
        Some(serde_json::to_string(&share).unwrap()),
    ));
    assert_eq!(first.status, 200, "{}", first.body);
    let version_after_first = fixture
        .store
        .collab
        .lock()
        .unwrap()
        .clone()
        .unwrap()
        .version;
    let second = node_b.handle(&v2(
        &token,
        Method::Put,
        "/api/v2/shares",
        Some(serde_json::to_string(&share).unwrap()),
    ));
    assert_eq!(second.status, 200, "{}", second.body);
    let version_after_second = fixture
        .store
        .collab
        .lock()
        .unwrap()
        .clone()
        .unwrap()
        .version;
    assert_eq!(
        version_after_second,
        version_after_first + 1,
        "every persistent collaboration mutation must advance the generation"
    );
}

#[test]
fn deployment_modes_and_prerequisites_are_validated() {
    let multi = DeploymentConfig {
        mode: DeploymentMode::MultiNodeSelfHosted,
        database: DatabaseBackend::Postgres,
        media: MediaBackend::SharedObjectStore,
        realtime: RealtimeBackend::Shared,
        workers: WorkerBackend::Shared,
        node_id: Some("node-a".into()),
    };
    assert_eq!(validate_deployment(&multi), Ok(()));

    let incomplete = DeploymentConfig {
        database: DatabaseBackend::Sqlite,
        media: MediaBackend::LocalFiles,
        realtime: RealtimeBackend::InProcess,
        workers: WorkerBackend::InProcess,
        node_id: None,
        ..multi.clone()
    };
    let errors = validate_deployment(&incomplete).unwrap_err();
    for expected in [
        DeploymentError::MissingNodeId,
        DeploymentError::MultiNodeRequiresPostgres,
        DeploymentError::MultiNodeRequiresSharedMedia,
        DeploymentError::MultiNodeRequiresSharedRealtime,
        DeploymentError::MultiNodeRequiresSharedWorkers,
    ] {
        assert!(errors.contains(&expected), "missing {expected:?}");
    }

    let local = DeploymentConfig {
        mode: DeploymentMode::LocalDesktop,
        database: DatabaseBackend::JsonFiles,
        media: MediaBackend::LocalFiles,
        realtime: RealtimeBackend::InProcess,
        workers: WorkerBackend::InProcess,
        node_id: None,
    };
    assert_eq!(validate_deployment(&local), Ok(()));
    let single = DeploymentConfig {
        mode: DeploymentMode::SingleNodeSelfHosted,
        database: DatabaseBackend::Sqlite,
        ..multi.clone()
    };
    assert_eq!(validate_deployment(&single), Ok(()));
    let json_single = DeploymentConfig {
        database: DatabaseBackend::JsonFiles,
        ..single.clone()
    };
    assert!(
        validate_deployment(&json_single)
            .unwrap_err()
            .contains(&DeploymentError::SingleNodeRequiresSqliteOrPostgres)
    );

    let mut vars = BTreeMap::new();
    assert_eq!(deployment_from_env(&vars).unwrap(), None);
    vars.insert(
        "ION_OF_NOTES_DEPLOYMENT_MODE".into(),
        "multi-node-self-hosted".into(),
    );
    vars.insert("ION_OF_NOTES_DATABASE_BACKEND".into(), "postgres".into());
    vars.insert("ION_OF_NOTES_NODE_ID".into(), "node-a".into());
    let parsed = deployment_from_env(&vars).unwrap().unwrap();
    assert_eq!(parsed, multi);
    assert_eq!(
        ion_of_notes::cluster::deployment::validate_runtime_prerequisites(&parsed, true, false)
            .unwrap_err(),
        DeploymentError::MultiNodeWiringUnavailable
    );
    assert_eq!(
        ion_of_notes::cluster::deployment::validate_runtime_prerequisites(&single, false, false)
            .unwrap_err(),
        DeploymentError::SingleNodeRequiresDatabaseChoice
    );
    assert!(
        ion_of_notes::cluster::deployment::validate_runtime_prerequisites(&single, true, false)
            .is_ok()
    );
    assert_eq!(
        ion_of_notes::cluster::deployment::validate_runtime_prerequisites(&multi, true, true),
        Ok(())
    );
}

#[test]
fn runtime_backend_resolution_requires_matching_compiled_adapters() {
    let local = DeploymentConfig {
        mode: DeploymentMode::LocalDesktop,
        database: DatabaseBackend::Sqlite,
        media: MediaBackend::LocalFiles,
        realtime: RealtimeBackend::InProcess,
        workers: WorkerBackend::InProcess,
        node_id: None,
    };
    let single_sqlite = DeploymentConfig {
        mode: DeploymentMode::SingleNodeSelfHosted,
        database: DatabaseBackend::Sqlite,
        ..local.clone()
    };
    let single_postgres = DeploymentConfig {
        mode: DeploymentMode::SingleNodeSelfHosted,
        database: DatabaseBackend::Postgres,
        ..single_sqlite.clone()
    };
    let multi = DeploymentConfig {
        mode: DeploymentMode::MultiNodeSelfHosted,
        database: DatabaseBackend::Postgres,
        media: MediaBackend::SharedObjectStore,
        realtime: RealtimeBackend::Shared,
        workers: WorkerBackend::Shared,
        node_id: Some("node-a".into()),
    };
    let compiled = RuntimeFeatures {
        postgres: true,
        redis: true,
        cluster_wired: false,
    };
    let without_postgres = RuntimeFeatures {
        postgres: false,
        ..compiled
    };
    let mut vars = BTreeMap::new();
    let path = std::path::Path::new("data.db");

    // Legacy startup without a mode stays backward compatible.
    let resolved = resolve_runtime_backend(None, compiled, None, &vars).unwrap();
    assert_eq!(resolved.database, RuntimeDatabase::JsonFiles);
    let resolved = resolve_runtime_backend(None, compiled, Some(path), &vars).unwrap();
    assert_eq!(resolved.database, RuntimeDatabase::Sqlite);
    vars.insert(
        "ION_OF_NOTES_POSTGRES_URL".into(),
        "postgres://user:pass@db/app".into(),
    );
    let errors = resolve_runtime_backend(None, without_postgres, None, &vars).unwrap_err();
    assert!(
        errors.contains(&DeploymentError::DatabaseFeatureUnavailable(
            DatabaseBackend::Postgres
        ))
    );
    let errors = resolve_runtime_backend(None, compiled, Some(path), &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::ConflictingDatabaseSelection));
    let resolved = resolve_runtime_backend(None, compiled, None, &vars).unwrap();
    assert_eq!(
        resolved.database,
        RuntimeDatabase::Postgres("postgres://user:pass@db/app".into())
    );

    // Local desktop rejects PostgreSQL and Redis overrides.
    let errors = resolve_runtime_backend(Some(&local), compiled, None, &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::LocalRejectsExternalOverrides));
    vars.remove("ION_OF_NOTES_POSTGRES_URL");
    vars.insert("ION_OF_NOTES_REDIS_URL".into(), "redis://127.0.0.1".into());
    let errors = resolve_runtime_backend(Some(&local), compiled, None, &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::LocalRejectsExternalOverrides));
    vars.remove("ION_OF_NOTES_REDIS_URL");
    // A declared SQLite backend in local-desktop mode requires --database.
    let errors = resolve_runtime_backend(Some(&local), compiled, None, &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::LocalSqliteRequiresDatabase));
    let resolved = resolve_runtime_backend(Some(&local), compiled, Some(path), &vars).unwrap();
    assert_eq!(resolved.database, RuntimeDatabase::Sqlite);

    // Single-node and multi-node require an explicit, compiled adapter choice.
    let errors = resolve_runtime_backend(Some(&single_sqlite), compiled, None, &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::SingleNodeRequiresDatabaseChoice));
    let resolved =
        resolve_runtime_backend(Some(&single_sqlite), compiled, Some(path), &vars).unwrap();
    assert_eq!(resolved.database, RuntimeDatabase::Sqlite);
    let errors =
        resolve_runtime_backend(Some(&single_postgres), compiled, Some(path), &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::ConflictingDatabaseSelection));
    assert!(errors.contains(&DeploymentError::PostgresUrlMissing));
    vars.insert(
        "ION_OF_NOTES_POSTGRES_URL".into(),
        "postgres://user:pass@db/app".into(),
    );
    let errors =
        resolve_runtime_backend(Some(&single_postgres), without_postgres, None, &vars).unwrap_err();
    assert!(
        errors.contains(&DeploymentError::DatabaseFeatureUnavailable(
            DatabaseBackend::Postgres
        ))
    );
    let resolved = resolve_runtime_backend(Some(&single_postgres), compiled, None, &vars).unwrap();
    assert!(matches!(resolved.database, RuntimeDatabase::Postgres(_)));

    // Multi-node needs explicit shared wiring, compiled postgres/redis
    // adapters and a shared Redis rate-limit URL.
    let errors = resolve_runtime_backend(Some(&multi), compiled, None, &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::MultiNodeWiringUnavailable));
    let wired = RuntimeFeatures {
        cluster_wired: true,
        ..compiled
    };
    let errors = resolve_runtime_backend(
        Some(&multi),
        RuntimeFeatures {
            postgres: false,
            ..wired
        },
        None,
        &vars,
    )
    .unwrap_err();
    assert!(
        errors.contains(&DeploymentError::DatabaseFeatureUnavailable(
            DatabaseBackend::Postgres
        ))
    );
    let errors = resolve_runtime_backend(Some(&multi), wired, None, &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::MultiNodeRequiresRedis));
    vars.insert("ION_OF_NOTES_REDIS_URL".into(), "redis://127.0.0.1".into());
    let errors = resolve_runtime_backend(
        Some(&multi),
        RuntimeFeatures {
            redis: false,
            ..wired
        },
        None,
        &vars,
    )
    .unwrap_err();
    assert!(errors.contains(&DeploymentError::RedisFeatureUnavailable));
    vars.insert(
        "ION_OF_NOTES_SHARED_CONTENT_DIR".into(),
        "/shared/ion-content".into(),
    );
    let resolved = resolve_runtime_backend(Some(&multi), wired, None, &vars).unwrap();
    assert!(matches!(resolved.database, RuntimeDatabase::Postgres(_)));
    assert_eq!(resolved.redis_url.as_deref(), Some("redis://127.0.0.1"));
    assert_eq!(
        resolved.shared_content_dir.as_deref(),
        Some(std::path::Path::new("/shared/ion-content"))
    );
}

#[test]
fn local_desktop_backend_resolution_is_honest_about_explicit_choices() {
    let compiled = RuntimeFeatures {
        postgres: false,
        redis: false,
        cluster_wired: false,
    };
    let local_config = |database: DatabaseBackend| DeploymentConfig {
        mode: DeploymentMode::LocalDesktop,
        database,
        media: MediaBackend::LocalFiles,
        realtime: RealtimeBackend::InProcess,
        workers: WorkerBackend::InProcess,
        node_id: None,
    };
    let path = std::path::Path::new("local.db");

    // Default local mode preserves historical selection: JSON without
    // --database and SQLite with it.
    let mut vars = BTreeMap::new();
    vars.insert(
        "ION_OF_NOTES_DEPLOYMENT_MODE".into(),
        "local-desktop".into(),
    );
    let parsed = deployment_from_env(&vars).unwrap().unwrap();
    assert_eq!(parsed.database, DatabaseBackend::JsonFiles);
    let resolved = resolve_runtime_backend(Some(&parsed), compiled, None, &vars).unwrap();
    assert_eq!(resolved.database, RuntimeDatabase::JsonFiles);
    let resolved = resolve_runtime_backend(Some(&parsed), compiled, Some(path), &vars).unwrap();
    assert_eq!(resolved.database, RuntimeDatabase::Sqlite);

    // Explicit SQLite through the environment requires --database.
    vars.insert("ION_OF_NOTES_DATABASE_BACKEND".into(), "sqlite".into());
    let parsed = deployment_from_env(&vars).unwrap().unwrap();
    assert_eq!(parsed.database, DatabaseBackend::Sqlite);
    let errors = resolve_runtime_backend(Some(&parsed), compiled, None, &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::LocalSqliteRequiresDatabase));
    let resolved = resolve_runtime_backend(Some(&parsed), compiled, Some(path), &vars).unwrap();
    assert_eq!(resolved.database, RuntimeDatabase::Sqlite);

    // Explicit JSON rejects --database and otherwise selects JSON only.
    vars.insert("ION_OF_NOTES_DATABASE_BACKEND".into(), "json".into());
    let parsed = deployment_from_env(&vars).unwrap().unwrap();
    assert_eq!(parsed.database, DatabaseBackend::JsonFiles);
    let errors = resolve_runtime_backend(Some(&parsed), compiled, Some(path), &vars).unwrap_err();
    assert!(errors.contains(&DeploymentError::ConflictingDatabaseSelection));
    let resolved = resolve_runtime_backend(Some(&parsed), compiled, None, &vars).unwrap();
    assert_eq!(resolved.database, RuntimeDatabase::JsonFiles);

    // Direct config declarations follow the same explicit rules.
    let json = local_config(DatabaseBackend::JsonFiles);
    assert_eq!(
        resolve_runtime_backend(Some(&json), compiled, None, &BTreeMap::new())
            .unwrap()
            .database,
        RuntimeDatabase::JsonFiles
    );
    let errors =
        resolve_runtime_backend(Some(&json), compiled, Some(path), &BTreeMap::new()).unwrap_err();
    assert!(errors.contains(&DeploymentError::ConflictingDatabaseSelection));
    let sqlite = local_config(DatabaseBackend::Sqlite);
    let errors =
        resolve_runtime_backend(Some(&sqlite), compiled, None, &BTreeMap::new()).unwrap_err();
    assert!(errors.contains(&DeploymentError::LocalSqliteRequiresDatabase));
    assert_eq!(
        resolve_runtime_backend(Some(&sqlite), compiled, Some(path), &BTreeMap::new())
            .unwrap()
            .database,
        RuntimeDatabase::Sqlite
    );

    // Legacy no-mode startup keeps its historical JSON/SQLite behavior and
    // still rejects external database conflicts.
    let legacy = resolve_runtime_backend(None, compiled, None, &BTreeMap::new()).unwrap();
    assert_eq!(legacy.database, RuntimeDatabase::JsonFiles);
    let legacy = resolve_runtime_backend(None, compiled, Some(path), &BTreeMap::new()).unwrap();
    assert_eq!(legacy.database, RuntimeDatabase::Sqlite);
}

#[test]
fn revision_coordinator_serializes_write_leases_and_rejects_stale_commits() {
    let coordinator = Arc::new(InMemoryRevisionCoordinator::new());
    let first = coordinator
        .acquire("ws", "node-a", Duration::from_millis(100))
        .unwrap();
    assert_eq!(
        coordinator
            .acquire("ws", "node-b", Duration::from_millis(50))
            .unwrap_err()
            .kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(coordinator.commit("ws", "node-a", 2).unwrap(), 2);
    assert_eq!(
        coordinator.commit("ws", "node-a", 1).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    drop(first);
    let second = coordinator
        .acquire("ws", "node-b", Duration::from_millis(200))
        .unwrap();
    assert_eq!(second.revision(), 2);
    assert_eq!(coordinator.commit("ws", "node-b", 3).unwrap(), 3);
    assert_eq!(
        coordinator.commit("ws", "node-a", 4).unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    drop(second);
    assert_eq!(coordinator.revision("ws").unwrap(), 3);
}

#[test]
fn two_nodes_share_revisions_uploads_access_and_restart_recovery() {
    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let owner = login(&mut node_a, "owner@workspace.local", "cluster-secret");

    let created = node_a.handle(&v1(
        &owner,
        Method::Post,
        "/api/pages",
        Some(
            serde_json::to_string(&PageDraft {
                title: "From node A".into(),
                icon: "A".into(),
                parent: None,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(created.status, 201, "{}", created.body);
    let page: Page = response_data(&created);
    let read_b = node_b.handle(&v1(
        &owner,
        Method::Get,
        &format!("/api/pages/{}", page.id),
        None,
    ));
    assert_eq!(read_b.status, 200, "{}", read_b.body);
    let page_b: Page = response_data(&read_b);
    assert_eq!(page_b.title, "From node A");

    let mut edited = page_b;
    edited.title = "Edited on node B".into();
    let update_b = node_b.handle(&v1(
        &owner,
        Method::Patch,
        &format!("/api/pages/{}", edited.id),
        Some(serde_json::to_string(&edited).unwrap()),
    ));
    assert_eq!(update_b.status, 200, "{}", update_b.body);
    let read_a = node_a.handle(&v1(
        &owner,
        Method::Get,
        &format!("/api/pages/{}", edited.id),
        None,
    ));
    let page_a: Page = response_data(&read_a);
    assert_eq!(page_a.title, "Edited on node B");
    assert!(node_a.workspace.version > 1);
    assert_eq!(fixture.revision.revision("cluster workspace").unwrap(), 0);
    assert_eq!(
        fixture
            .revision
            .revision(&node_a.workspace.settings.id)
            .unwrap(),
        node_a.workspace.version
    );

    let video = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    let mut upload = v2(
        &owner,
        Method::Post,
        "/api/v2/media/video?page_id=p-home",
        None,
    );
    upload.body_bytes = Some(video.to_vec());
    let uploaded = node_a.handle(&upload);
    assert_eq!(uploaded.status, 201, "{}", uploaded.body);
    let descriptor: serde_json::Value = response_data(&uploaded);
    let upload_id = descriptor["id"].as_str().unwrap().to_string();
    let synced = node_b.handle(&v2(&owner, Method::Get, "/api/pages/p-home", None));
    assert!(synced.status == 404 || synced.status == 200);
    assert_eq!(node_b.read_video_blob(&upload_id).unwrap(), video);

    let guest = login(&mut node_a, "alex@workspace.local", "guest-secret");
    assert_eq!(
        node_b
            .handle(&v1(&guest, Method::Get, "/api/pages/p-home", None))
            .status,
        200
    );
    let denied = Share {
        page_id: "p-home".into(),
        subject: "alex@workspace.local".into(),
        access: Access::None,
    };
    let share = node_a.handle(&v1(
        &owner,
        Method::Put,
        "/api/shares",
        Some(serde_json::to_string(&denied).unwrap()),
    ));
    assert_eq!(share.status, 200, "{}", share.body);
    assert_eq!(
        node_b
            .handle(&v1(&guest, Method::Get, "/api/pages/p-home", None))
            .status,
        403
    );

    let mut restarted = fixture.node("node-c");
    let recovered = restarted.handle(&v1(
        &owner,
        Method::Get,
        &format!("/api/pages/{}", page.id),
        None,
    ));
    assert_eq!(recovered.status, 200, "{}", recovered.body);
    let recovered_page: Page = response_data(&recovered);
    assert_eq!(recovered_page.title, "Edited on node B");
    assert_eq!(restarted.read_video_blob(&upload_id).unwrap(), video);
    let _ = fixture
        .content
        .list(&fixture.workspace.settings.id)
        .unwrap();
}

#[test]
fn concurrent_writes_on_two_nodes_serialize_under_the_workspace_lease() {
    let fixture = ClusterFixture::new();
    let mut setup = fixture.node("node-a");
    let token = login(&mut setup, "owner@workspace.local", "cluster-secret");
    let node_a = Arc::new(Mutex::new(fixture.node("node-a")));
    let node_b = Arc::new(Mutex::new(fixture.node("node-b")));
    let mut home: Page =
        response_data(&setup.handle(&v1(&token, Method::Get, "/api/pages/p-home", None)));
    home.title = "Home edited on A".into();
    let mut start: Page =
        response_data(&setup.handle(&v1(&token, Method::Get, "/api/pages/p-start", None)));
    start.title = "Start edited on B".into();
    let body_a = serde_json::to_string(&home).unwrap();
    let body_b = serde_json::to_string(&start).unwrap();
    let token_a = token.clone();
    let token_b = token.clone();
    let writer_a = {
        let node_a = Arc::clone(&node_a);
        std::thread::spawn(move || {
            node_a
                .lock()
                .unwrap()
                .handle(&v1(
                    &token_a,
                    Method::Patch,
                    "/api/pages/p-home",
                    Some(body_a),
                ))
                .status
        })
    };
    let writer_b = {
        let node_b = Arc::clone(&node_b);
        std::thread::spawn(move || {
            node_b
                .lock()
                .unwrap()
                .handle(&v1(
                    &token_b,
                    Method::Patch,
                    "/api/pages/p-start",
                    Some(body_b),
                ))
                .status
        })
    };
    assert_eq!(writer_a.join().unwrap(), 200);
    assert_eq!(writer_b.join().unwrap(), 200);
    let workspace = <SharedStore as WorkspaceStore>::load(&fixture.store)
        .unwrap()
        .unwrap();
    assert_eq!(workspace.page("p-home").unwrap().title, "Home edited on A");
    assert_eq!(
        workspace.page("p-start").unwrap().title,
        "Start edited on B"
    );
    assert_eq!(
        fixture.revision.revision(&workspace.settings.id).unwrap(),
        workspace.version
    );
}

#[test]
fn session_revocation_and_cross_node_cache_invalidation_are_consistent() {
    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let token = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    // Node B now caches the resolved session.
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    let logout = node_a.handle(&v2(&token, Method::Post, "/api/v2/auth/logout", None));
    assert_eq!(logout.status, 200, "{}", logout.body);
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        401
    );
}

#[test]
fn cluster_roster_and_account_writes_publish_events_and_revoke_peers() {
    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let owner = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let guest = login(&mut node_a, "alex@workspace.local", "guest-secret");
    let workspace_id = fixture.workspace.settings.id.clone();
    assert_eq!(
        node_b
            .handle(&v1(&guest, Method::Get, "/api/pages/p-home", None))
            .status,
        200
    );
    // Profile changes go through the cluster document transaction and publish
    // an access event even though they do not touch workspace pages.
    let before_profile = fixture.events.latest_seq(&workspace_id).unwrap();
    let profile = node_a.handle(&v2(
        &owner,
        Method::Patch,
        "/api/v2/auth/account",
        Some(serde_json::json!({ "name": "Cluster Owner" }).to_string()),
    ));
    assert_eq!(profile.status, 200, "{}", profile.body);
    assert!(
        fixture
            .store
            .collab
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .members
            .iter()
            .any(|member| member.id == "m-owner" && member.name == "Cluster Owner")
    );
    assert!(fixture.events.latest_seq(&workspace_id).unwrap() > before_profile);

    // Removing a guest deletes auth records and publishes both document
    // access and session invalidation; the peer rejects the old token without
    // needing a warm-up request beyond normal dispatch.
    let before_remove = fixture.events.latest_seq(&workspace_id).unwrap();
    let removed = node_a.handle(&v2(
        &owner,
        Method::Delete,
        "/api/v2/members/m-guest-1",
        None,
    ));
    assert_eq!(removed.status, 200, "{}", removed.body);
    assert!(
        fixture.events.latest_seq(&workspace_id).unwrap() > before_remove,
        "member removal must publish cluster invalidation events"
    );
    assert_eq!(
        node_b
            .handle(&v1(&guest, Method::Get, "/api/pages/p-home", None))
            .status,
        401
    );
    assert_eq!(
        node_b
            .handle(&v2(&guest, Method::Get, "/api/v2/workspace", None))
            .status,
        401
    );
}

#[test]
fn clustered_digest_worker_claim_preserves_concurrent_roster_and_share_changes() {
    use jiff::Timestamp;
    use std::collections::VecDeque;

    let due = "2026-12-14T08:00:00Z".parse::<Timestamp>().unwrap();
    let mut fixture = ClusterFixture::new();
    let mut collab = fixture.collab.clone();
    let mut value = serde_json::to_value(&collab).unwrap();
    value["weekly_digests"]["m-guest-1"] = serde_json::json!({
        "start": due.as_second() - 6 * 24 * 60 * 60,
        "due": due.as_second(),
    });
    collab = serde_json::from_value(value).unwrap();
    collab.changes = VecDeque::from([ion_of_notes::collab::Change {
        seq: 1,
        page_id: "p-home".into(),
        op: ion_of_notes::collab::ChangeOp::Update,
        actor: "m-owner".into(),
        occurred_at: Some(due.as_second() - 3600),
    }]);
    fixture.collab = collab.clone();
    *fixture.store.collab.lock().unwrap() = Some(collab);

    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let owner = login(&mut node_a, "owner@workspace.local", "cluster-secret");

    let share = Share {
        page_id: "p-home".into(),
        subject: "m-guest-1".into(),
        access: Access::View,
    };
    let shared = node_a.handle(&v1(
        &owner,
        Method::Put,
        "/api/shares",
        Some(serde_json::to_string(&share).unwrap()),
    ));
    assert_eq!(shared.status, 200, "{}", shared.body);
    let removed = node_a.handle(&v2(
        &owner,
        Method::Delete,
        "/api/v2/members/m-guest-2",
        None,
    ));
    assert_eq!(removed.status, 200, "{}", removed.body);

    // Node B's in-memory collaboration state is still the stale pre-change
    // snapshot. The production worker claims the digest lease through a
    // cloned wiring outside the server lock, then the guarded claim reloads
    // first, preserves newer membership/share state and fences the attempt.
    let due_ms = due.as_millisecond() as u64;
    let candidates = node_b.digest_lease_candidates(due);
    let (page_updates, candidate_job) = candidates
        .into_iter()
        .find(|(page_updates, _)| !*page_updates)
        .expect("weekly digest lease candidate");
    let wiring = node_b.cluster_wiring().expect("cluster wiring");
    let lease = wiring
        .claim_worker(&candidate_job, due_ms, 5 * 60 * 1000)
        .unwrap()
        .expect("outside-lock digest worker lease");
    let delivery = node_b
        .claim_digest_with_lease(due, page_updates, &lease)
        .expect("clustered digest claim")
        .expect("guest digest is due");
    assert_eq!(delivery.recipient, "alex@workspace.local");
    assert!(
        node_a.claim_weekly_digest(due).unwrap().is_none(),
        "only one clustered worker may claim the due digest"
    );
    let job = format!(
        "digest:weekly:{}:m-guest-1:{}:{}",
        fixture.workspace.settings.id,
        due.as_second() - 6 * 24 * 60 * 60,
        due.as_second()
    );
    assert_eq!(candidate_job, job);
    assert_eq!(
        fixture
            .workers
            .owner(&job, due.as_millisecond() as u64)
            .unwrap()
            .as_deref(),
        Some("node-b"),
        "delivery is fenced to the claiming node"
    );
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert!(!stored.members.iter().any(|member| member.id == "m-guest-2"));
    assert!(stored.shares.iter().any(|stored| {
        stored.page_id == "p-home" && stored.subject == "m-guest-1" && stored.access == Access::View
    }));

    node_b.complete_weekly_digest(&delivery).unwrap();
    assert_eq!(
        fixture
            .workers
            .owner(&job, due.as_millisecond() as u64)
            .unwrap(),
        None,
        "completion releases the digest worker lease"
    );
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert!(stored.members.iter().any(|member| member.id == "m-guest-1"));
    assert!(
        serde_json::to_value(&stored).unwrap()["weekly_digests"]
            .get("m-guest-1")
            .is_some()
    );
}

fn fixture_with_pending_webhook_delivery() -> ClusterFixture {
    use ion_of_notes::webhooks::WebhookDelivery;

    let mut fixture = ClusterFixture::new();
    let mut collab = fixture.collab.clone();
    collab.webhook_deliveries.push(WebhookDelivery {
        id: "delivery-retry".into(),
        subscription_id: "wh-1".into(),
        event_id: "evt-1".into(),
        payload: "{}".into(),
        attempts: 1,
        last_status: Some(500),
        last_error: Some("simulated failure".into()),
        delivered: false,
        next_attempt_at: Some("2020-01-01T00:00:00Z".into()),
        dead_lettered: false,
    });
    fixture.collab = collab.clone();
    *fixture.store.collab.lock().unwrap() = Some(collab);
    fixture
}

#[test]
fn clustered_http_webhook_retry_reports_persistence_failure_and_reconciles() {
    use ion_of_notes::webhooks::WebhookDelivery;

    let fixture = fixture_with_pending_webhook_delivery();
    let mut node = fixture.node("node-a");
    let owner = login(&mut node, "owner@workspace.local", "cluster-secret");

    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let failed = node.handle(&v2(
        &owner,
        Method::Post,
        "/api/v2/webhook_deliveries/retry",
        None,
    ));
    assert_eq!(failed.status, 503, "{}", failed.body);
    assert!(
        failed.body.contains("service_unavailable"),
        "failed persistence must not report success: {}",
        failed.body
    );
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert_eq!(
        stored.webhook_deliveries[0].next_attempt_at.as_deref(),
        Some("2020-01-01T00:00:00Z"),
        "rejected retry leaves the durable schedule unchanged"
    );
    assert_eq!(
        node.webhook_deliveries()[0].next_attempt_at.as_deref(),
        Some("2020-01-01T00:00:00Z"),
        "rejected retry restores the authoritative in-memory schedule"
    );

    fixture.store.fail_snapshots.store(false, Ordering::SeqCst);
    let listed = node.handle(&v2(&owner, Method::Get, "/api/v2/webhook_deliveries", None));
    assert_eq!(listed.status, 200, "{}", listed.body);
    let deliveries: Vec<WebhookDelivery> = response_data(&listed);
    assert_eq!(
        deliveries[0].next_attempt_at.as_deref(),
        Some("2020-01-01T00:00:00Z")
    );

    let accepted = node.handle(&v2(
        &owner,
        Method::Post,
        "/api/v2/webhook_deliveries/retry",
        None,
    ));
    assert_eq!(accepted.status, 200, "{}", accepted.body);
    let deliveries: Vec<WebhookDelivery> = response_data(&accepted);
    let accepted_at = deliveries[0].next_attempt_at.clone();
    assert_ne!(accepted_at.as_deref(), Some("2020-01-01T00:00:00Z"));
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert_eq!(stored.webhook_deliveries[0].next_attempt_at, accepted_at);

    // Reopening a fresh node preserves the accepted retry from shared storage.
    let mut restarted = fixture.node("node-b");
    let listed = restarted.handle(&v2(&owner, Method::Get, "/api/v2/webhook_deliveries", None));
    assert_eq!(listed.status, 200, "{}", listed.body);
    let deliveries: Vec<WebhookDelivery> = response_data(&listed);
    assert_eq!(deliveries[0].next_attempt_at, accepted_at);
}

#[test]
fn clustered_http_webhook_retry_reconciles_uncertain_commit_acknowledgment() {
    use ion_of_notes::webhooks::WebhookDelivery;

    let fixture = fixture_with_pending_webhook_delivery();
    let mut node = fixture.node("node-a");
    let owner = login(&mut node, "owner@workspace.local", "cluster-secret");
    fixture
        .store
        .fail_after_commit
        .store(true, Ordering::SeqCst);

    let response = node.handle(&v2(
        &owner,
        Method::Post,
        "/api/v2/webhook_deliveries/retry",
        None,
    ));
    assert_eq!(
        response.status, 200,
        "reconciled committed retry must report success: {}",
        response.body
    );
    let deliveries: Vec<WebhookDelivery> = response_data(&response);
    let committed_at = deliveries[0].next_attempt_at.clone();
    assert_ne!(committed_at.as_deref(), Some("2020-01-01T00:00:00Z"));
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert_eq!(stored.webhook_deliveries[0].next_attempt_at, committed_at);
    assert_eq!(
        node.webhook_deliveries()[0].next_attempt_at,
        committed_at,
        "uncertain acknowledgment reconciles in-memory state with the committed store"
    );

    let listed = node.handle(&v2(&owner, Method::Get, "/api/v2/webhook_deliveries", None));
    assert_eq!(listed.status, 200, "{}", listed.body);
    let deliveries: Vec<WebhookDelivery> = response_data(&listed);
    assert_eq!(deliveries[0].next_attempt_at, committed_at);
}

#[test]
fn clustered_http_webhook_retry_updates_pending_deliveries() {
    use ion_of_notes::webhooks::WebhookDelivery;

    let mut fixture = ClusterFixture::new();
    let mut collab = fixture.collab.clone();
    collab.webhook_deliveries.push(WebhookDelivery {
        id: "delivery-retry".into(),
        subscription_id: "wh-1".into(),
        event_id: "evt-1".into(),
        payload: "{}".into(),
        attempts: 1,
        last_status: Some(500),
        last_error: Some("simulated failure".into()),
        delivered: false,
        next_attempt_at: Some("2020-01-01T00:00:00Z".into()),
        dead_lettered: false,
    });
    fixture.collab = collab.clone();
    *fixture.store.collab.lock().unwrap() = Some(collab);

    let mut node = fixture.node("node-a");
    let owner = login(&mut node, "owner@workspace.local", "cluster-secret");
    let response = node.handle(&v2(
        &owner,
        Method::Post,
        "/api/v2/webhook_deliveries/retry",
        None,
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let deliveries: Vec<WebhookDelivery> = response_data(&response);
    assert_eq!(deliveries.len(), 1);
    assert_ne!(
        deliveries[0].next_attempt_at.as_deref(),
        Some("2020-01-01T00:00:00Z"),
        "cluster retry must update the pending delivery"
    );
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert_ne!(
        stored.webhook_deliveries[0].next_attempt_at.as_deref(),
        Some("2020-01-01T00:00:00Z"),
        "cluster retry must persist the updated delivery"
    );
}

#[test]
fn rejected_collaboration_mutations_do_not_become_durable_later() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let owner = login(&mut node, "owner@workspace.local", "cluster-secret");

    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let rejected_member = node.handle(&v2(
        &owner,
        Method::Post,
        "/api/v2/members",
        Some(
            serde_json::to_string(&MemberDraft {
                name: "Rejected Member".into(),
                email: "rejected@workspace.local".into(),
                role: Role::Guest,
            })
            .unwrap(),
        ),
    ));
    assert!(
        !(200..300).contains(&rejected_member.status),
        "{}",
        rejected_member.body
    );
    assert!(
        node.collab
            .members
            .iter()
            .all(|member| member.email != "rejected@workspace.local"),
        "failed membership mutation must not remain installed in memory"
    );
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert!(
        stored
            .members
            .iter()
            .all(|member| member.email != "rejected@workspace.local")
    );

    let rejected_share = Share {
        page_id: "p-home".into(),
        subject: "m-guest-1".into(),
        access: Access::Edit,
    };
    let rejected_share_response = node.handle(&v2(
        &owner,
        Method::Put,
        "/api/v2/shares",
        Some(serde_json::to_string(&rejected_share).unwrap()),
    ));
    assert!(
        !(200..300).contains(&rejected_share_response.status),
        "{}",
        rejected_share_response.body
    );
    assert!(
        node.collab
            .shares
            .iter()
            .all(|share| share != &rejected_share)
    );

    fixture.store.fail_snapshots.store(false, Ordering::SeqCst);
    let mut page = node.workspace.page("p-home").unwrap().clone();
    page.title = "Unrelated accepted write".into();
    let accepted = node.handle(&v1(
        &owner,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(accepted.status, 200, "{}", accepted.body);
    let stored = fixture.store.collab.lock().unwrap().clone().unwrap();
    assert!(
        stored
            .members
            .iter()
            .all(|member| member.email != "rejected@workspace.local"),
        "a later unrelated write made a rejected membership mutation durable"
    );
    assert!(
        stored.shares.iter().all(|share| share != &rejected_share),
        "a later unrelated write made a rejected share mutation durable"
    );

    let mut restarted = fixture.node("node-b");
    assert!(
        restarted
            .collab
            .members
            .iter()
            .all(|member| member.email != "rejected@workspace.local")
    );
    let listed = restarted.handle(&v2(&owner, Method::Get, "/api/v2/shares", None));
    assert_eq!(listed.status, 200, "{}", listed.body);
    let shares: ListResponse<Share> = response_data(&listed);
    assert!(shares.results.iter().all(|share| share != &rejected_share));
}

#[test]
fn failed_persistence_requires_recovery_and_fails_closed_until_reload_succeeds() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let owner = login(&mut node, "owner@workspace.local", "cluster-secret");
    assert_eq!(
        node.handle(&v2(&owner, Method::Get, "/api/v2/pages", None))
            .status,
        200
    );
    let loads_after_warm = fixture.store.snapshot_loads.load(Ordering::SeqCst);

    // Pre-commit persistence failure invalidates the projection cache. While
    // authoritative recovery is unavailable, requests must fail closed rather
    // than serving the cached/local projection.
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    fixture.store.fail_loads.store(true, Ordering::SeqCst);
    let failed = node.handle(&v2(
        &owner,
        Method::Post,
        "/api/v2/members",
        Some(
            serde_json::to_string(&MemberDraft {
                name: "Recovery Candidate".into(),
                email: "recovery@workspace.local".into(),
                role: Role::Guest,
            })
            .unwrap(),
        ),
    ));
    assert!(!(200..300).contains(&failed.status), "{}", failed.body);
    let blocked = node.handle(&v2(&owner, Method::Get, "/api/v2/pages", None));
    assert_eq!(
        blocked.status, 503,
        "requests must fail closed while required recovery is unavailable: {}",
        blocked.body
    );
    fixture.store.fail_snapshots.store(false, Ordering::SeqCst);
    fixture.store.fail_loads.store(false, Ordering::SeqCst);
    let recovered = node.handle(&v2(&owner, Method::Get, "/api/v2/pages", None));
    assert_eq!(recovered.status, 200, "{}", recovered.body);
    assert!(
        fixture.store.snapshot_loads.load(Ordering::SeqCst) > loads_after_warm,
        "recovery must perform a fresh authoritative snapshot load"
    );
    assert!(
        node.collab
            .members
            .iter()
            .all(|member| member.email != "recovery@workspace.local")
    );

    // A committed write whose acknowledgment is lost returns an error, but
    // the next successful recovery must expose the committed authoritative
    // state; an unavailable reload keeps the node fail-closed first.
    fixture
        .store
        .fail_after_commit
        .store(true, Ordering::SeqCst);
    fixture.store.fail_loads.store(true, Ordering::SeqCst);
    let mut page = node.workspace.page("p-home").unwrap().clone();
    page.title = "Uncertain but committed write".into();
    let uncertain = node.handle(&v1(
        &owner,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert!(
        !(200..300).contains(&uncertain.status),
        "lost commit acknowledgment must not be reported as success: {}",
        uncertain.body
    );
    let blocked = node.handle(&v2(&owner, Method::Get, "/api/v2/pages", None));
    assert_eq!(blocked.status, 503, "{}", blocked.body);
    fixture.store.fail_loads.store(false, Ordering::SeqCst);
    let read = node.handle(&v1(&owner, Method::Get, "/api/pages/p-home", None));
    assert_eq!(read.status, 200, "{}", read.body);
    let loaded: Page = response_data(&read);
    assert_eq!(
        loaded.title, "Uncertain but committed write",
        "recovered projection must reflect the committed authoritative state"
    );
}

fn assert_rejected_mutation_absent_after_read_write_restart(
    fixture: &ClusterFixture,
    node: &mut WorkspaceServer,
    token: &str,
    label: &str,
    mut absent: impl FnMut(&mut WorkspaceServer) -> bool,
) {
    fixture.store.fail_snapshots.store(false, Ordering::SeqCst);
    let read = node.handle(&v2(token, Method::Get, "/api/v2/workspace", None));
    assert_eq!(
        read.status, 200,
        "{label}: recovery read failed: {}",
        read.body
    );
    assert!(
        absent(node),
        "{label}: rejected mutation present after recovery read"
    );

    let mut page = node.workspace.page("p-home").unwrap().clone();
    page.title = format!("Unrelated accepted write ({label})");
    let write = node.handle(&v1(
        token,
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(
        write.status, 200,
        "{label}: unrelated write failed: {}",
        write.body
    );
    assert!(
        absent(node),
        "{label}: rejected mutation became durable after unrelated write"
    );

    let mut restarted = fixture.node("restart-node");
    let read = restarted.handle(&v2(token, Method::Get, "/api/v2/workspace", None));
    assert_eq!(
        read.status, 200,
        "{label}: restart read failed: {}",
        read.body
    );
    assert!(
        absent(&mut restarted),
        "{label}: rejected mutation present after restart"
    );
}

#[test]
fn failed_mutation_matrix_stays_absent_through_read_unrelated_write_and_restart() {
    use ion_of_notes::model::{CommentInput, ParentDto, RichText};
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    assert_eq!(
        node.handle(&v2(&token, Method::Get, "/api/v2/workspace", None))
            .status,
        200
    );

    // Membership path.
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let failed = node.handle(&v2(
        &token,
        Method::Post,
        "/api/v2/members",
        Some(
            serde_json::to_string(&MemberDraft {
                name: "Rejected Matrix Member".into(),
                email: "matrix-member@workspace.local".into(),
                role: Role::Guest,
            })
            .unwrap(),
        ),
    ));
    assert!(!(200..300).contains(&failed.status), "{}", failed.body);
    assert_rejected_mutation_absent_after_read_write_restart(
        &fixture,
        &mut node,
        &token,
        "membership",
        |server| {
            server
                .collab
                .members
                .iter()
                .all(|member| member.email != "matrix-member@workspace.local")
        },
    );

    // Sharing path.
    let rejected_share = Share {
        page_id: "p-home".into(),
        subject: "m-guest-1".into(),
        access: Access::Edit,
    };
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let failed = node.handle(&v2(
        &token,
        Method::Put,
        "/api/v2/shares",
        Some(serde_json::to_string(&rejected_share).unwrap()),
    ));
    assert!(!(200..300).contains(&failed.status), "{}", failed.body);
    assert_rejected_mutation_absent_after_read_write_restart(
        &fixture,
        &mut node,
        &token,
        "sharing",
        |server| {
            server
                .collab
                .shares
                .iter()
                .all(|share| share != &rejected_share)
        },
    );

    // Account profile path.
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let failed = node.handle(&v2(
        &token,
        Method::Patch,
        "/api/v2/auth/account",
        Some(serde_json::json!({ "name": "Rejected Account Name" }).to_string()),
    ));
    assert!(!(200..300).contains(&failed.status), "{}", failed.body);
    assert_rejected_mutation_absent_after_read_write_restart(
        &fixture,
        &mut node,
        &token,
        "account",
        |server| {
            server
                .collab
                .members
                .iter()
                .all(|member| member.name != "Rejected Account Name")
        },
    );

    // Comment path.
    let comment_count = node.workspace.comments.len();
    let comment_input = CommentInput {
        parent: ParentDto::Page {
            page_id: "p-home".into(),
        },
        discussion_id: None,
        property_id: None,
        anchor: None,
        rich_text: vec![RichText::text("Rejected matrix comment")],
        attachments: Vec::new(),
        display_name: None,
    };
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let failed = node.handle(&v2(
        &token,
        Method::Post,
        "/api/v2/comments",
        Some(serde_json::to_string(&comment_input).unwrap()),
    ));
    assert!(!(200..300).contains(&failed.status), "{}", failed.body);
    assert_rejected_mutation_absent_after_read_write_restart(
        &fixture,
        &mut node,
        &token,
        "comment",
        move |server| server.workspace.comments.len() == comment_count,
    );

    // Whole-workspace replacement path.
    let mut rejected_workspace = node.workspace.clone();
    rejected_workspace.name = "Rejected Workspace Replace".into();
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let failed = node.handle(&v2(
        &token,
        Method::Put,
        "/api/v2/workspace",
        Some(serde_json::to_string(&rejected_workspace).unwrap()),
    ));
    assert!(!(200..300).contains(&failed.status), "{}", failed.body);
    assert_rejected_mutation_absent_after_read_write_restart(
        &fixture,
        &mut node,
        &token,
        "workspace",
        |server| server.workspace.name != "Rejected Workspace Replace",
    );

    // CRDT path: seed the authoritative document before injecting failure.
    let block_id = node.workspace.page("p-home").unwrap().blocks[0].id.clone();
    let (initial, _) = node
        .cluster_crdt_sync("p-home", None)
        .expect("initial crdt sync");
    let client = Doc::new();
    let text_ref = client.get_or_insert_text(format!("block:{block_id}"));
    client
        .transact_mut()
        .apply_update(Update::decode_v1(&initial).unwrap())
        .unwrap();
    let length = text_ref.get_string(&client.transact()).len() as u32;
    let rejected_update = {
        let mut txn = client.transact_mut();
        text_ref.insert(&mut txn, length, "Rejected CRDT update");
        txn.encode_diff_v1(&StateVector::default())
    };
    let check_crdt = |server: &mut WorkspaceServer| {
        let (update, _) = server
            .cluster_crdt_sync("p-home", None)
            .expect("recovered crdt sync");
        let doc = Doc::new();
        doc.transact_mut()
            .apply_update(Update::decode_v1(&update).unwrap())
            .unwrap();
        let text = doc
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&doc.transact());
        !text.contains("Rejected CRDT update")
    };
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let rejected = node.cluster_apply_crdt_update("p-home", &rejected_update, "m-owner");
    assert!(rejected.is_err(), "rejected CRDT update must fail");
    assert_rejected_mutation_absent_after_read_write_restart(
        &fixture, &mut node, &token, "crdt", check_crdt,
    );
}

#[test]
fn failed_membership_removal_keeps_auth_session_usable() {
    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let owner = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let guest = login(&mut node_a, "alex@workspace.local", "guest-secret");
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let removed = node_a.handle(&v2(
        &owner,
        Method::Delete,
        "/api/v2/members/m-guest-1",
        None,
    ));
    assert_eq!(removed.status, 500, "{}", removed.body);
    fixture.store.fail_snapshots.store(false, Ordering::SeqCst);
    assert_eq!(
        node_b
            .handle(&v1(&guest, Method::Get, "/api/pages/p-home", None))
            .status,
        200,
        "failed collaboration removal must not delete the auth account first"
    );
}

#[test]
fn two_node_event_log_reset_converges_rich_page_documents() {
    use ion_of_notes::model::{
        Block, BlockKind, PageProperty, PropertyType, PropertyValue, RichText,
    };
    use yrs::updates::decoder::Decode;
    use yrs::updates::encoder::Encode;
    use yrs::{Doc, GetString, ReadTxn, Transact, Update};

    fn apply_doc(doc: &Doc, update: &[u8]) {
        let mut txn = doc.transact_mut();
        txn.apply_update(Update::decode_v1(update).expect("decodable update"))
            .expect("apply update");
    }
    let mut fixture = ClusterFixture::new();
    let mut workspace = fixture.workspace.clone();
    workspace.ensure_data_sources();
    let page = workspace.page_mut("p-home").unwrap();
    page.blocks.push(Block::new(
        "reset-extra-block",
        BlockKind::Paragraph,
        "Extra block before reset",
    ));
    page.properties.insert(
        "priority".into(),
        PageProperty::new(
            "priority",
            PropertyType::RichText,
            PropertyValue::RichText(vec![RichText::text("High")]),
        ),
    );
    fixture.workspace = workspace.clone();
    *fixture.store.workspace.lock().unwrap() = Some(workspace);

    let bus = Arc::new(ToggleEventBus::new());
    let mut node_a = fixture.node_with_events("node-a", bus.clone());
    let mut node_b = fixture.node_with_events("node-b", bus.clone());
    for page_id in ["p-home", "p-tasks"] {
        let (seed_a, _) = node_a.cluster_crdt_sync(page_id, None).expect("seed A");
        let (seed_b, _) = node_b.cluster_crdt_sync(page_id, None).expect("seed B");
        assert_eq!(seed_a, seed_b);
    }
    let (baseline_seed, _) = node_b.cluster_crdt_sync("p-home", None).expect("baseline");
    let baseline = Doc::new();
    apply_doc(&baseline, &baseline_seed);

    bus.set_force_reset(true);
    assert!(matches!(
        node_a.cluster_pull_events().expect("reset A"),
        ClusterEventProgress::Resynced { .. }
    ));
    assert!(matches!(
        node_b.cluster_pull_events().expect("reset B"),
        ClusterEventProgress::Resynced { .. }
    ));
    bus.set_force_reset(false);

    for page_id in ["p-home", "p-tasks"] {
        let (_, vector_a) = node_a.cluster_crdt_sync(page_id, None).expect("sync A");
        let (_, vector_b) = node_b.cluster_crdt_sync(page_id, None).expect("sync B");
        assert_same_state_vector(
            &vector_a,
            &vector_b,
            &format!("{page_id}: reset state vectors differ"),
        );
    }
    let baseline_vector = {
        let txn = baseline.transact();
        txn.state_vector().encode_v1()
    };
    let (catch_up, _) = node_b
        .cluster_crdt_sync("p-home", Some(&baseline_vector))
        .expect("sync baseline after reset");
    apply_doc(&baseline, &catch_up);
    assert_eq!(
        baseline
            .get_or_insert_text("title")
            .get_string(&baseline.transact()),
        fixture.workspace.page("p-home").unwrap().title.as_str()
    );
    let block_id = fixture.workspace.page("p-home").unwrap().blocks[0]
        .id
        .clone();
    assert_eq!(
        baseline
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&baseline.transact()),
        fixture.workspace.page("p-home").unwrap().blocks[0].plain_text()
    );
}

#[test]
fn event_log_reset_loads_the_shared_authoritative_generation() {
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, Text, Transact, Update};

    fn apply_doc(doc: &Doc, update: &[u8]) {
        let mut txn = doc.transact_mut();
        txn.apply_update(Update::decode_v1(update).expect("decodable update"))
            .expect("apply update");
    }

    let fixture = ClusterFixture::new();
    let bus = Arc::new(ToggleEventBus::new());
    let mut node_a = fixture.node_with_events("node-a", bus.clone());
    let mut node_b = fixture.node_with_events("node-b", bus.clone());
    let page = node_a.workspace.page("p-home").unwrap().clone();
    let page_id = page.id.clone();
    let block_id = page.blocks[0].id.clone();
    let (seed_a, _) = node_a.cluster_crdt_sync(&page_id, None).expect("seed A");
    node_b.cluster_crdt_sync(&page_id, None).expect("seed B");

    let writer = Doc::new();
    apply_doc(&writer, &seed_a);
    let length = writer
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&writer.transact())
        .len();
    let update = {
        let block = writer.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = writer.transact_mut();
        block.insert(&mut txn, length as u32, " divergent");
        txn.encode_diff_v1(&yrs::StateVector::default())
    };
    node_a
        .cluster_apply_crdt_update(&page_id, &update, "m-owner")
        .expect("apply on A only");

    bus.set_force_reset(true);
    assert!(matches!(
        node_a.cluster_pull_events().expect("reset A"),
        ClusterEventProgress::Resynced { .. }
    ));
    assert!(matches!(
        node_b.cluster_pull_events().expect("reset B"),
        ClusterEventProgress::Resynced { .. }
    ));
    bus.set_force_reset(false);

    let (sync_a, vector_a) = node_a.cluster_crdt_sync(&page_id, None).expect("sync A");
    let (sync_b, vector_b) = node_b.cluster_crdt_sync(&page_id, None).expect("sync B");
    assert_same_state_vector(
        &vector_a,
        &vector_b,
        "reset nodes load one shared authoritative generation",
    );
    let expected_text = format!("{} divergent", page.blocks[0].plain_text());
    for sync in [&sync_a, &sync_b] {
        let client = Doc::new();
        apply_doc(&client, sync);
        assert_eq!(
            client
                .get_or_insert_text(format!("block:{block_id}"))
                .get_string(&client.transact()),
            expected_text,
            "authoritative content must appear once"
        );
    }
    assert_eq!(
        fixture
            .store
            .workspace
            .lock()
            .unwrap()
            .clone()
            .unwrap()
            .page(&page_id)
            .unwrap()
            .blocks[0]
            .text,
        expected_text
    );
}

#[test]
fn in_memory_worker_renewal_identity_preserves_newer_operations_with_equal_expiry() {
    let workers = InMemoryWorkerCoordinator::new();
    let claimed = workers
        .claim("webhooks:ws", "node-a", 1_000, 500)
        .unwrap()
        .expect("claim");
    assert_eq!(claimed.renewal_revision, 0);
    let first = workers
        .renew(&claimed, 1_300, 200)
        .unwrap()
        .expect("first renewal");
    let second = workers
        .renew(&claimed, 1_400, 100)
        .unwrap()
        .expect("second renewal");
    let third = workers.renew(&claimed, 1_500, 0).err();
    assert!(third.is_some(), "zero ttl must still be rejected");
    assert_eq!(first.expires_at_ms, 1_500);
    assert_eq!(second.expires_at_ms, 1_500);
    assert_eq!(first.renewal_revision, 1);
    assert_eq!(second.renewal_revision, 2);

    // Older representations, including equal-expiration renewals, cannot
    // release the newest operation.
    workers.release(&claimed).unwrap();
    assert_eq!(
        workers.owner("webhooks:ws", 1_400).unwrap().as_deref(),
        Some("node-a")
    );
    workers.release(&first).unwrap();
    assert_eq!(
        workers.owner("webhooks:ws", 1_400).unwrap().as_deref(),
        Some("node-a")
    );
    workers.release(&second).unwrap();
    assert!(workers.owner("webhooks:ws", 1_400).unwrap().is_none());

    // Reassignment after expiry advances generation and resets operation
    // identity; delayed release from the old period stays inert.
    let old = workers
        .claim("webhooks:ws", "node-a", 2_000, 100)
        .unwrap()
        .expect("old ownership");
    let replacement = workers
        .claim("webhooks:ws", "node-b", 2_200, 500)
        .unwrap()
        .expect("replacement ownership");
    assert!(replacement.generation > old.generation);
    assert_eq!(replacement.renewal_revision, 0);
    workers.release(&old).unwrap();
    assert_eq!(
        workers.owner("webhooks:ws", 2_300).unwrap().as_deref(),
        Some("node-b")
    );
    workers.release(&replacement).unwrap();
    assert!(workers.owner("webhooks:ws", 2_300).unwrap().is_none());
}

#[test]
fn worker_leases_prevent_duplicate_work_and_recover_after_expiry() {
    let workers = InMemoryWorkerCoordinator::new();
    let lease_a = workers
        .claim("webhooks:ws", "node-a", 1_000, 500)
        .unwrap()
        .expect("lease a");
    assert!(
        workers
            .claim("webhooks:ws", "node-b", 1_200, 500)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        workers.owner("webhooks:ws", 1_200).unwrap().as_deref(),
        Some("node-a")
    );
    let renewed = workers
        .renew(&lease_a, 1_300, 500)
        .unwrap()
        .expect("renewed");
    assert_eq!(renewed.expires_at_ms, 1_800);
    let lease_b = workers
        .claim("webhooks:ws", "node-b", 1_900, 500)
        .unwrap()
        .expect("takeover after expiry");
    assert!(lease_b.generation > lease_a.generation);
    assert!(workers.renew(&lease_a, 1_950, 500).unwrap().is_none());
    workers.release(&lease_a).unwrap();
    assert_eq!(
        workers.owner("webhooks:ws", 1_950).unwrap().as_deref(),
        Some("node-b")
    );
    workers.release(&lease_b).unwrap();
    assert!(workers.owner("webhooks:ws", 1_950).unwrap().is_none());

    let fixture = ClusterFixture::new();
    let node_a = fixture.node("node-a");
    let node_b = fixture.node("node-b");
    let lease = node_a
        .claim_worker_job("webhooks:ws", 10, 500)
        .unwrap()
        .expect("node a lease");
    assert!(
        node_b
            .claim_worker_job("webhooks:ws", 20, 500)
            .unwrap()
            .is_none()
    );
    node_a.release_worker_job(&lease).unwrap();
    assert!(
        node_b
            .claim_worker_job("webhooks:ws", 30, 500)
            .unwrap()
            .is_some()
    );
    let lease = node_a
        .claim_worker_job("webhooks:fenced", 100, 50)
        .unwrap()
        .expect("fenced lease");
    let taken = node_b
        .claim_worker_job("webhooks:fenced", 200, 50)
        .unwrap()
        .expect("takeover lease");
    assert!(node_a.renew_worker_job(&lease, 210, 50).unwrap().is_none());
    assert!(node_b.renew_worker_job(&taken, 210, 50).unwrap().is_some());
}

#[test]
fn cross_instance_events_preserve_order_resume_and_fail_over() {
    let bus = InMemoryEventBus::new(2);
    let mut receiver = bus.subscribe("ws").unwrap();
    let change = |seq: u64| ion_of_notes::collab::Change {
        seq,
        page_id: "p-home".into(),
        op: ion_of_notes::collab::ChangeOp::Update,
        actor: "m-owner".into(),
        occurred_at: Some(1),
    };
    assert_eq!(
        bus.publish(
            "ws",
            ClusterEvent::Change {
                node_id: "node-a".into(),
                change: change(1)
            }
        )
        .unwrap(),
        1
    );
    assert_eq!(
        bus.publish(
            "ws",
            ClusterEvent::Awareness {
                node_id: "node-a".into(),
                awareness: Awareness {
                    session_id: "s-1".into(),
                    member_id: "m-owner".into(),
                    name: "Owner".into(),
                    color: "#000000".into(),
                    page_id: "p-home".into(),
                    block_id: "b-1".into(),
                    index: 0,
                    selection_end: None,
                },
            }
        )
        .unwrap(),
        2
    );
    let first = match receiver.try_recv().unwrap() {
        ClusterSubscriptionEvent::Event(envelope) => envelope,
        other => panic!("expected event, got {other:?}"),
    };
    let second = match receiver.try_recv().unwrap() {
        ClusterSubscriptionEvent::Event(envelope) => envelope,
        other => panic!("expected event, got {other:?}"),
    };
    assert!(first.seq < second.seq);
    let page = bus.resume("ws", 1, 10).unwrap();
    assert_eq!(page.events.len(), 1);
    assert_eq!(page.events[0].seq, 2);
    assert!(!page.reset_required);
    bus.publish(
        "ws",
        ClusterEvent::AuthChanged {
            node_id: "node-a".into(),
            member_id: Some("m-owner".into()),
        },
    )
    .unwrap();
    bus.publish(
        "ws",
        ClusterEvent::AccessChanged {
            node_id: "node-b".into(),
            reason: "share changed".into(),
        },
    )
    .unwrap();
    let overflowed = bus.resume("ws", 0, 10).unwrap();
    assert!(overflowed.reset_required);
    assert_eq!(overflowed.latest_seq, 4);
    assert!(overflowed.earliest_seq > 1);
    assert!(overflowed.events.is_empty());
    let ahead = bus.resume("ws", 10, 10).unwrap();
    assert!(
        ahead.reset_required,
        "cursor ahead of latest must require reset"
    );
    assert_eq!(ahead.latest_seq, 4);
    assert!(ahead.events.is_empty());
    let current = bus.resume("ws", 4, 10).unwrap();
    assert!(!current.reset_required);
    assert!(current.events.is_empty());
    let empty = bus.resume("missing-workspace", 3, 10).unwrap();
    assert!(
        empty.reset_required,
        "cursor ahead of an empty history requires reset"
    );
    assert_eq!(empty.latest_seq, 0);

    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let token = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let mut receiver = node_b.realtime().subscribe();
    let created = node_a.handle(&v1(
        &token,
        Method::Post,
        "/api/pages",
        Some(
            serde_json::to_string(&PageDraft {
                title: "Broadcast from A".into(),
                icon: "B".into(),
                parent: None,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(created.status, 201, "{}", created.body);
    // Node B pulls the shared event even before a local write.
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    let message = receiver.try_recv().expect("cross-node change event");
    assert!(matches!(message, ServerMessage::Change { .. }));
    let awareness = |session: &str| Awareness {
        session_id: session.into(),
        member_id: "m-owner".into(),
        name: "Owner".into(),
        color: "#000000".into(),
        page_id: "p-home".into(),
        block_id: "p-home-b0".into(),
        index: 0,
        selection_end: None,
    };
    node_a
        .publish_awareness(awareness("session-a"))
        .expect("awareness publish");
    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    let mut saw_awareness = false;
    while let Ok(message) = receiver.try_recv() {
        if matches!(
            message,
            ServerMessage::Awareness { .. } | ServerMessage::AwarenessDelta { .. }
        ) {
            saw_awareness = true;
        }
    }
    assert!(saw_awareness, "cross-node awareness was not distributed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_node_http_and_websocket_reconnect_survive_an_interruption() {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::http::HeaderValue;

    let fixture = ClusterFixture::new();
    let workspace_id = fixture.workspace.settings.id.clone();
    let server_a = Arc::new(Mutex::new(fixture.node("node-a")));
    let server_b = Arc::new(Mutex::new(fixture.node("node-b")));
    let (base_a, handle_a) =
        common::start_loopback(router_with_server(Arc::clone(&server_a))).await;
    let (base_b, handle_b) =
        common::start_loopback(router_with_server(Arc::clone(&server_b))).await;
    let login_base = base_a.clone();
    let token = tokio::task::spawn_blocking(move || {
        remote_login(&login_base, "owner@workspace.local", "cluster-secret")
            .expect("login")
            .token
    })
    .await
    .unwrap();
    let mut client_a = Client::with_token(RemoteRest::connect(&base_a, &token), &token);
    let mut client_b = Client::with_token(RemoteRest::connect(&base_b, &token), &token);
    let first = client_a
        .create_page_v2(&PageDraft {
            title: "Created on A".into(),
            icon: "A".into(),
            parent: None,
        })
        .expect("create on A");
    assert_eq!(
        client_b.get_page_v2(&first.id).unwrap().title,
        "Created on A"
    );
    let second = client_b
        .create_page_v2(&PageDraft {
            title: "Created on B".into(),
            icon: "B".into(),
            parent: None,
        })
        .expect("create on B");
    assert_eq!(
        client_a.get_page_v2(&second.id).unwrap().title,
        "Created on B"
    );

    let ws_a = format!(
        "{}/ws/workspace/{workspace_id}",
        base_a.replacen("http://", "ws://", 1)
    );
    let mut request = ws_a.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
    );
    let (mut socket_a, _) = connect_async(request).await.expect("connect A");
    let mut seq = 0;
    let mut ready = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while !ready {
        let message = tokio::time::timeout_at(deadline, socket_a.next())
            .await
            .expect("ready timeout")
            .expect("socket closed")
            .expect("socket error");
        if let Message::Text(text) = message {
            let parsed: ServerMessage = serde_json::from_str(text.as_str()).unwrap();
            if let ServerMessage::Ready { seq: latest, .. } = parsed {
                seq = latest;
                ready = true;
            }
        }
    }
    let live = client_b
        .create_page_v2(&PageDraft {
            title: "Live from B".into(),
            icon: "L".into(),
            parent: None,
        })
        .expect("live create on B");
    let mut saw_live = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while !saw_live {
        let message = tokio::time::timeout_at(deadline, socket_a.next())
            .await
            .expect("live cross-node timeout")
            .expect("socket closed")
            .expect("socket error");
        if let Message::Text(text) = message {
            let parsed: ServerMessage = serde_json::from_str(text.as_str()).unwrap();
            if let ServerMessage::Change { change } = parsed
                && change.page_id == live.id
            {
                saw_live = true;
            }
        }
    }
    let _ = socket_a.close(None).await;
    drop(socket_a);

    // Reconnect through the other node with a prior cursor and replay backlog.
    let ws_b = format!(
        "{}/ws/workspace/{workspace_id}?since={seq}",
        base_b.replacen("http://", "ws://", 1)
    );
    let mut request = ws_b.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
    );
    let (mut socket_b, _) = connect_async(request).await.expect("connect B");
    let mut replayed = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while !replayed {
        let message = tokio::time::timeout_at(deadline, socket_b.next())
            .await
            .expect("reconnect timeout")
            .expect("socket closed")
            .expect("socket error");
        if let Message::Text(text) = message {
            let parsed: ServerMessage = serde_json::from_str(text.as_str()).unwrap();
            if let ServerMessage::Change { change } = parsed
                && change.page_id == live.id
            {
                replayed = true;
            }
        }
    }
    let _ = socket_b.close(None).await;
    drop(socket_b);

    // Interrupt node A; node B remains usable and a restarted node recovers.
    handle_a.abort();
    drop(server_a);
    assert_eq!(client_b.get_page_v2(&live.id).unwrap().title, "Live from B");
    let restarted = fixture.node("node-a-restarted");
    let (base_c, handle_c) =
        common::start_loopback(router_with_server(Arc::new(Mutex::new(restarted)))).await;
    let mut client_c = Client::with_token(RemoteRest::connect(&base_c, &token), &token);
    assert_eq!(client_c.get_page_v2(&live.id).unwrap().title, "Live from B");
    handle_b.abort();
    handle_c.abort();
}

#[test]
fn local_content_store_keeps_uploads_scoped_and_bounded() {
    let root = common::temp_dir("cluster-content");
    let store = ion_of_notes::cluster::LocalContentStore::new(root.clone());
    store.put("ws-a", "upload-1", b"alpha").unwrap();
    store.put("ws-b", "upload-1", b"beta").unwrap();
    assert_eq!(store.get("ws-a", "upload-1").unwrap().unwrap(), b"alpha");
    assert_eq!(store.get("ws-b", "upload-1").unwrap().unwrap(), b"beta");
    assert_eq!(
        store.read_range("ws-a", "upload-1", 1, 3).unwrap().unwrap(),
        b"lph"
    );
    assert!(store.read_range("ws-b", "missing", 0, 4).unwrap().is_none());
    assert_eq!(store.len("ws-a", "upload-1").unwrap(), Some(5));
    assert_eq!(store.list("ws-a").unwrap(), vec!["upload-1".to_string()]);
    assert!(store.put("ws-a", "../escape", b"bad").is_err());
    assert!(store.get("ws-b", "missing").unwrap().is_none());
    store.delete("ws-a", "upload-1").unwrap();
    assert!(store.get("ws-a", "upload-1").unwrap().is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn shared_store_outage_fails_closed_and_recovers() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    assert_eq!(
        node.handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );

    *fixture.store.workspace.lock().unwrap() = None;
    let missing = node.handle(&v1(&token, Method::Get, "/api/pages", None));
    assert_eq!(missing.status, 503, "{}", missing.body);
    assert!(missing.body.contains("shared workspace state is missing"));
    let missing_page = node.handle(&v1(&token, Method::Get, "/api/pages/p-home", None));
    assert_eq!(missing_page.status, 503, "{}", missing_page.body);

    *fixture.store.workspace.lock().unwrap() = Some(fixture.workspace.clone());
    *fixture.store.collab.lock().unwrap() = None;
    let missing_collab = node.handle(&v1(&token, Method::Get, "/api/pages", None));
    assert_eq!(missing_collab.status, 503, "{}", missing_collab.body);

    *fixture.store.collab.lock().unwrap() = Some(fixture.collab.clone());
    assert_eq!(
        node.handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
}

#[test]
fn event_bus_outage_retries_reset_resyncs_and_fails_closed() {
    let fixture = ClusterFixture::new();
    let bus = Arc::new(ToggleEventBus::new());
    let mut node = fixture.node_with_events("node-a", bus.clone());
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    let mut receiver = node.realtime().subscribe();

    bus.set_force_reset(true);
    let reset = node.handle(&v1(&token, Method::Get, "/api/pages", None));
    assert_eq!(reset.status, 200, "{}", reset.body);
    let message = receiver.try_recv().expect("reset resync broadcast");
    assert!(matches!(message, ServerMessage::Resync { .. }));
    bus.set_force_reset(false);

    bus.set_fail_resume(true);
    let unavailable = node.handle(&v1(&token, Method::Get, "/api/pages", None));
    assert_eq!(unavailable.status, 503, "{}", unavailable.body);
    assert!(unavailable.body.contains("event resume failed"));
    bus.set_fail_resume(false);
    assert_eq!(
        node.handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );

    bus.set_fail_publish(true);
    let created = node.handle(&v1(
        &token,
        Method::Post,
        "/api/pages",
        Some(
            serde_json::to_string(&PageDraft {
                title: "Queued event".into(),
                icon: "Q".into(),
                parent: None,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(created.status, 201, "{}", created.body);
    let workspace_id = &fixture.workspace.settings.id;
    assert_eq!(
        fixture
            .store
            .pending_cluster_publications(workspace_id, 10)
            .unwrap()
            .len(),
        1
    );
    bus.set_fail_publish(false);
    assert_eq!(
        node.handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    assert!(
        fixture
            .store
            .pending_cluster_publications(workspace_id, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn repeated_cluster_publish_failure_retains_all_pending_events() {
    let fixture = ClusterFixture::new();
    let bus = Arc::new(ToggleEventBus::new());
    let mut node = fixture.node_with_events("node-a", bus.clone());
    bus.set_fail_publish(true);
    for session_id in ["a", "b", "c"] {
        publish_test_awareness(&mut node, session_id);
    }
    for _ in 0..2 {
        assert!(
            matches!(node.cluster_pull_events(), Err(ClusterFailure::PublicationPending(source)) if source.to_string().contains("simulated event bus publish outage"))
        );
        assert_eq!(node.pending_cluster_events(), 3);
    }
    bus.set_fail_publish(false);
    node.cluster_pull_events().unwrap();
    assert_eq!(node.pending_cluster_events(), 0);
    assert_published_awareness(&node, &bus, &["a", "b", "c"]);
}

#[test]
fn cluster_publish_preserves_order_after_partial_retry() {
    let fixture = ClusterFixture::new();
    let bus = Arc::new(ToggleEventBus::new());
    let mut node = fixture.node_with_events("node-a", bus.clone());
    bus.set_fail_publish(true);
    for session_id in ["a", "b", "c"] {
        publish_test_awareness(&mut node, session_id);
    }
    *bus.publish_budget.lock().unwrap() = Some(1);
    bus.set_fail_publish(false);
    assert!(node.cluster_pull_events().is_err());
    assert_eq!(node.pending_cluster_events(), 2);
    assert_published_awareness(&node, &bus, &["a"]);

    *bus.publish_budget.lock().unwrap() = None;
    publish_test_awareness(&mut node, "d");
    node.cluster_pull_events().unwrap();
    assert_eq!(node.pending_cluster_events(), 0);
    assert_published_awareness(&node, &bus, &["a", "b", "c", "d"]);
}

fn publish_test_awareness(node: &mut WorkspaceServer, session_id: &str) {
    node.publish_awareness(Awareness {
        session_id: session_id.into(),
        member_id: "m-owner".into(),
        name: "Owner".into(),
        color: "#000000".into(),
        page_id: "p-home".into(),
        block_id: "p-home-b0".into(),
        index: 0,
        selection_end: None,
    })
    .unwrap();
}

fn assert_published_awareness(node: &WorkspaceServer, bus: &ToggleEventBus, expected: &[&str]) {
    let page = bus.resume(&node.workspace.settings.id, 0, 64).unwrap();
    let sessions: Vec<_> = page
        .events
        .into_iter()
        .map(|envelope| match envelope.event {
            ClusterEvent::Awareness { awareness, .. } => awareness.session_id,
            other => panic!("unexpected event: {other:?}"),
        })
        .collect();
    assert_eq!(sessions, expected);
}

#[test]
fn failed_cluster_event_is_retried_without_replaying_the_applied_prefix() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let mut peer = fixture.node("node-b");
    let mut receiver = node.realtime().subscribe();

    publish_test_awareness(&mut peer, "before-failure");
    fixture
        .events
        .publish(
            &fixture.workspace.settings.id,
            ClusterEvent::AccessChanged {
                node_id: "node-b".into(),
                reason: "share changed".into(),
            },
        )
        .unwrap();
    publish_test_awareness(&mut peer, "after-recovery");
    *fixture.store.workspace.lock().unwrap() = None;

    let failed_load = |result| {
        matches!(result, Err(ClusterFailure::EventApplicationFailed { source, .. })
        if matches!(*source, ClusterFailure::StateUnavailable { document: ClusterDocument::Workspace, source: None }))
    };
    assert!(failed_load(node.cluster_pull_events()));
    assert!(matches!(
        receiver.try_recv().unwrap(),
        ServerMessage::Awareness { members }
            if members.len() == 1 && members[0].session_id == "before-failure"
    ));
    assert!(failed_load(node.cluster_pull_events()));
    assert!(receiver.try_recv().is_err());

    *fixture.store.workspace.lock().unwrap() = Some(fixture.workspace.clone());
    node.cluster_pull_events().unwrap();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        ServerMessage::Awareness { members }
            if members.iter().any(|awareness| awareness.session_id == "after-recovery")
    ));
    node.cluster_pull_events().unwrap();
    assert!(receiver.try_recv().is_err());
}

#[test]
fn interrupted_cluster_reset_notifies_once_and_preserves_later_events() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let mut peer = fixture.node("node-b");
    let mut receiver = node.realtime().subscribe();
    for _ in 0..513 {
        publish_test_awareness(&mut peer, "retained-history");
    }
    *fixture.store.workspace.lock().unwrap() = None;
    assert!(
        node.cluster_pull_events()
            .unwrap_err()
            .to_string()
            .contains("shared workspace state is missing")
    );
    assert!(receiver.try_recv().is_err());

    publish_test_awareness(&mut peer, "during-reset");
    *fixture.store.workspace.lock().unwrap() = Some(fixture.workspace.clone());
    *fixture.store.collab.lock().unwrap() = None;
    assert!(
        node.cluster_pull_events()
            .unwrap_err()
            .to_string()
            .contains("shared collaboration state is missing")
    );
    assert!(receiver.try_recv().is_err());

    *fixture.store.collab.lock().unwrap() = Some(fixture.collab.clone());
    node.cluster_pull_events().unwrap();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        ServerMessage::Resync { .. }
    ));
    node.cluster_pull_events().unwrap();
    assert!(matches!(
        receiver.try_recv().unwrap(),
        ServerMessage::Awareness { members }
            if members.len() == 1 && members[0].session_id == "during-reset"
    ));
    assert!(receiver.try_recv().is_err());
}

#[test]
fn invalid_cluster_event_schedules_authoritative_reset_before_the_suffix() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let mut peer = fixture.node("node-b");
    let mut receiver = node.realtime().subscribe();
    let sequence = fixture
        .events
        .publish(
            &fixture.workspace.settings.id,
            ClusterEvent::CrdtUpdate {
                node_id: "node-b".into(),
                page_id: "p-home".into(),
                update: "not base64!".into(),
            },
        )
        .unwrap();
    publish_test_awareness(&mut peer, "after-invalid-update");
    assert!(
        matches!(node.cluster_pull_events(), Err(ClusterFailure::InvalidEvent { sequence: failed, source })
        if failed == sequence && source.kind() == io::ErrorKind::InvalidData)
    );
    assert!(receiver.try_recv().is_err());

    *fixture.store.workspace.lock().unwrap() = None;
    assert!(
        matches!(node.cluster_pull_events(), Err(ClusterFailure::ResetIncomplete { target, source })
        if target == sequence && matches!(*source, ClusterFailure::StateUnavailable { document: ClusterDocument::Workspace, source: None }))
    );
    *fixture.store.workspace.lock().unwrap() = Some(fixture.workspace.clone());
    assert_eq!(
        node.cluster_pull_events().unwrap(),
        ClusterEventProgress::Resynced { applied: sequence }
    );
    assert!(matches!(
        receiver.try_recv().unwrap(),
        ServerMessage::Resync { .. }
    ));
    node.cluster_pull_events().unwrap();
    assert!(
        matches!(receiver.try_recv().unwrap(), ServerMessage::Awareness { members }
        if members[0].session_id == "after-invalid-update")
    );
}

#[test]
fn bounded_cluster_pull_reports_applied_and_observed_sequences() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let mut peer = fixture.node("node-b");
    for _ in 0..500 {
        publish_test_awareness(&mut peer, "backlog");
    }
    assert_eq!(
        node.cluster_pull_events().unwrap(),
        ClusterEventProgress::Behind {
            applied: 256,
            target: 500
        }
    );
    publish_test_awareness(&mut peer, "newly-published");
    assert_eq!(
        node.cluster_pull_events().unwrap(),
        ClusterEventProgress::Current { applied: 501 }
    );
}

#[test]
fn clustered_request_requires_the_projection_to_catch_up() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let mut peer = fixture.node("node-b");
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    let server = Arc::new(Mutex::new(node));
    // Build outside Tokio so background polling cannot consume the test backlog.
    let router = router_with_server(Arc::clone(&server));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (base, handle) = runtime.block_on(common::start_loopback(router));
    let mut transport = RemoteRest::connect(&base, &token);
    for _ in 0..256 {
        publish_test_awareness(&mut peer, "first-page");
    }
    publish_test_awareness(&mut peer, "second-page");

    let request = v1(&token, Method::Get, "/api/pages", None);
    let behind = transport.handle(&request);
    assert_eq!(behind.status, 503, "{}", behind.body);
    assert!(behind.body.contains("cluster event catch-up pending"));
    assert_eq!(server.lock().unwrap().realtime().awareness().len(), 1);

    let caught_up = transport.handle(&request);
    assert_eq!(caught_up.status, 200, "{}", caught_up.body);
    assert_eq!(server.lock().unwrap().realtime().awareness().len(), 2);
    handle.abort();
}

#[test]
fn committed_cluster_mutation_survives_revision_mirror_failure_and_restart() {
    let fixture = ClusterFixture::new();
    let coordinator = Arc::new(ToggleRevisionCoordinator::default());
    let workspace_id = &fixture.workspace.settings.id;
    let mut node =
        fixture.node_with_adapters("node-a", fixture.events.clone(), coordinator.clone());
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    coordinator.fail_commit.store(true, Ordering::SeqCst);
    let response = node.handle(&create_cluster_page(&token));
    assert_eq!(response.status, 201, "{}", response.body);
    let page: Page = response_data(&response);
    let accepted = WorkspaceStore::load(&fixture.store).unwrap().unwrap();
    assert_eq!(accepted.page(&page.id).unwrap().title, page.title);
    assert!(coordinator.revision(workspace_id).unwrap() < accepted.version);
    drop(node);

    coordinator.fail_commit.store(false, Ordering::SeqCst);
    let mut restarted =
        fixture.node_with_adapters("node-b", fixture.events.clone(), coordinator.clone());
    let response = restarted.handle(&v1(
        &token,
        Method::Get,
        &format!("/api/pages/{}", page.id),
        None,
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    assert_eq!(
        coordinator.revision(workspace_id).unwrap(),
        accepted.version
    );
}

#[test]
fn clustered_workspace_replacement_keeps_scope_and_revisions() {
    let fixture = ClusterFixture::new();
    let workspace_id = &fixture.workspace.settings.id;
    let mut node = fixture.node("node-a");
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    assert_eq!(node.handle(&create_cluster_page(&token)).status, 201);
    let before = node.workspace.version;
    let mut imported = Workspace::seed("imported");
    imported.settings.id = "different-workspace".into();
    imported.version = 0;
    let response = node.handle(&v1(
        &token,
        Method::Put,
        "/api/workspace",
        Some(serde_json::to_string(&imported).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let accepted = WorkspaceStore::load(&fixture.store).unwrap().unwrap();
    assert_eq!(&accepted.settings.id, workspace_id);
    assert_eq!(accepted.version, before + 1);
    assert_eq!(
        fixture.revision.revision(workspace_id).unwrap(),
        accepted.version
    );
}

#[test]
fn cluster_mutation_requires_lease_and_successful_atomic_snapshot() {
    let fixture = ClusterFixture::new();
    let coordinator = Arc::new(ToggleRevisionCoordinator::default());
    let workspace_id = &fixture.workspace.settings.id;
    let mut node =
        fixture.node_with_adapters("node-a", fixture.events.clone(), coordinator.clone());
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    let request = create_cluster_page(&token);
    let event_seq = fixture.events.latest_seq(workspace_id).unwrap();
    let before = WorkspaceStore::load(&fixture.store).unwrap().unwrap();
    let before_collab = CollabStore::load(&fixture.store).unwrap().unwrap();
    coordinator.fail_acquire.store(true, Ordering::SeqCst);
    let denied = node.handle(&request);
    assert_eq!(denied.status, 503);
    coordinator.fail_acquire.store(false, Ordering::SeqCst);

    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    let failed = node.handle(&request);
    assert_eq!(failed.status, 500, "{}", failed.body);
    let persisted = WorkspaceStore::load(&fixture.store).unwrap().unwrap();
    let persisted_collab = CollabStore::load(&fixture.store).unwrap().unwrap();
    assert_eq!(persisted.pages.len(), before.pages.len());
    assert_eq!(persisted.version, before.version);
    assert_eq!(persisted_collab.version, before_collab.version);
    assert_eq!(fixture.events.latest_seq(workspace_id).unwrap(), event_seq);

    fixture.store.fail_snapshots.store(false, Ordering::SeqCst);
    let lease = coordinator
        .acquire(workspace_id, "ahead", Duration::ZERO)
        .unwrap();
    coordinator
        .commit(workspace_id, "ahead", before.version + 1)
        .unwrap();
    drop(lease);
    let stale = node.handle(&request);
    assert_eq!(stale.status, 503, "{}", stale.body);
    assert!(stale.body.contains("is behind the coordinated revision"));
    assert_eq!(fixture.events.latest_seq(workspace_id).unwrap(), event_seq);
}

fn create_cluster_page(token: &str) -> ApiRequest {
    let draft = PageDraft {
        title: "Authoritative cluster write".into(),
        icon: String::new(),
        parent: None,
    };
    v1(
        token,
        Method::Post,
        "/api/pages",
        Some(serde_json::to_string(&draft).unwrap()),
    )
}

#[test]
fn cluster_recovery_metrics_classify_outcomes_and_reset_latency() {
    use ion_of_notes::cluster::events::CrdtReseed;
    use ion_of_notes::cluster::{RecoveryMetrics, ReseedOutcome};
    use ion_of_notes::collab::{Change, ChangeOp};

    let mut metrics = RecoveryMetrics::default();
    for outcome in [
        ReseedOutcome::Applied,
        ReseedOutcome::NoLocalDocument,
        ReseedOutcome::MissingAuthoritativeUpdate,
        ReseedOutcome::InvalidUpdate,
        ReseedOutcome::IncompatibleGeneration,
        ReseedOutcome::RequiresReload,
    ] {
        metrics.record(outcome);
    }
    assert_eq!(metrics.authoritative_reseed_applications, 1);
    assert_eq!(metrics.missing_reseed_updates, 1);
    assert_eq!(metrics.incompatible_generations, 2);
    assert_eq!(metrics.documents_requiring_reload, 1);
    metrics.begin_recovery();
    metrics.record_recovery_failure();
    metrics.complete_recovery(Duration::from_millis(7));
    assert_eq!(metrics.outstanding_recoveries, 0);
    assert_eq!(metrics.recovery_failures, 1);
    assert_eq!(metrics.recovery_completions, 1);
    assert_eq!(metrics.max_recovery_micros, 7_000);

    let fixture = ClusterFixture::new();
    let bus = Arc::new(ToggleEventBus::new());
    let mut node = fixture.node_with_events("node-b", bus.clone());
    let page_id = "p-home".to_string();
    node.cluster_crdt_sync(&page_id, None)
        .expect("seed document");
    let workspace_id = fixture.workspace.settings.id.clone();
    bus.publish(
        &workspace_id,
        ClusterEvent::ChangeWithReseed {
            node_id: "node-x".into(),
            change: Change {
                seq: 1,
                page_id: page_id.clone(),
                op: ChangeOp::Update,
                actor: "m-owner".into(),
                occurred_at: None,
            },
            reseeds: vec![CrdtReseed {
                page_id: page_id.clone(),
                update: "not-base64".into(),
                ..Default::default()
            }],
        },
    )
    .unwrap();
    node.cluster_pull_events().expect("apply remote change");
    let observed = node.cluster_recovery_metrics();
    assert_eq!(
        observed.incompatible_generations, 1,
        "invalid carried update is classified"
    );
    assert!(
        observed.authoritative_reseed_applications >= 1,
        "authoritative reload covers the document"
    );
    assert_eq!(observed.outstanding_recoveries, 0);

    bus.set_force_reset(true);
    assert!(matches!(
        node.cluster_pull_events().expect("recover reset"),
        ClusterEventProgress::Resynced { .. }
    ));
    let observed = node.cluster_recovery_metrics();
    assert_eq!(observed.recovery_completions, 1);
    assert_eq!(observed.outstanding_recoveries, 0);
}

#[test]
fn sqlite_cluster_store_roundtrips_authoritative_crdt_documents() {
    let fixture = ClusterFixture::new();
    let dir = common::temp_dir("cluster-crdt-documents");
    let path = dir.join("shared.sqlite");
    let workspace_id = fixture.workspace.settings.id.clone();
    let store = SqliteStore::open(&path).unwrap();
    store
        .persist_snapshots(&fixture.workspace, &fixture.collab)
        .unwrap();
    store
        .persist_cluster_crdt_document(&workspace_id, "p-home", &[1, 2, 3])
        .unwrap();
    store
        .persist_cluster_crdt_document(&workspace_id, "p-tasks", &[4, 5])
        .unwrap();
    let reopened = SqliteStore::open(&path).unwrap();
    assert_eq!(
        reopened
            .load_cluster_crdt_document(&workspace_id, "p-home")
            .unwrap(),
        Some(vec![1, 2, 3])
    );
    assert_eq!(
        reopened
            .cluster_crdt_documents(&workspace_id)
            .unwrap()
            .len(),
        2
    );

    let record = ClusterPublication {
        id: "crdt-document-roundtrip".into(),
        event: ClusterEvent::AccessChanged {
            node_id: "node-a".into(),
            reason: "crdt document roundtrip".into(),
        },
    };
    let changes = ClusterCrdtChanges {
        documents: vec![("p-home".into(), vec![6, 7])],
        removed: vec!["p-tasks".into()],
    };
    reopened
        .persist_cluster_documents(
            &workspace_id,
            Some(&fixture.workspace),
            &fixture.collab,
            &record,
            None,
            &changes,
        )
        .unwrap();
    let reloaded = SqliteStore::open(&path).unwrap();
    assert_eq!(
        reloaded
            .load_cluster_crdt_document(&workspace_id, "p-home")
            .unwrap(),
        Some(vec![6, 7])
    );
    assert_eq!(
        reloaded
            .load_cluster_crdt_document(&workspace_id, "p-tasks")
            .unwrap(),
        None
    );
    assert_eq!(
        reloaded.cluster_crdt_documents(&workspace_id).unwrap(),
        vec![("p-home".to_string(), vec![6, 7])]
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn committed_cluster_event_is_delivered_after_publisher_restart() {
    let fixture = ClusterFixture::new();
    let bus = Arc::new(ToggleEventBus::new());
    let dir = common::temp_dir("cluster-publications");
    let path = dir.join("shared.sqlite");
    let store = SqliteStore::open(&path).unwrap();
    store
        .persist_snapshots(&fixture.workspace, &fixture.collab)
        .unwrap();
    let mut publisher =
        fixture.node_with_store("node-a", bus.clone(), fixture.revision.clone(), store);
    let token = login(&mut publisher, "owner@workspace.local", "cluster-secret");
    bus.set_fail_publish(true);
    let response = publisher.handle(&create_cluster_page(&token));
    assert_eq!(response.status, 201, "{}", response.body);
    let page: Page = response_data(&response);
    drop(publisher);

    bus.set_fail_publish(false);
    let workspace_id = &fixture.workspace.settings.id;
    let reopened = SqliteStore::open(&path).unwrap();
    let pending = reopened
        .pending_cluster_publications(workspace_id, 2)
        .unwrap();
    assert_eq!(pending.len(), 1);
    let accepted = reopened.load_workspace().unwrap().unwrap();
    let mut rejected = accepted.clone();
    rejected.bump_version();
    let mut rejected_collab = reopened.load_collab().unwrap().unwrap();
    rejected_collab.version += 1;
    assert!(
        reopened
            .persist_cluster_documents(
                workspace_id,
                Some(&rejected),
                &rejected_collab,
                &pending[0],
                None,
                &ClusterCrdtChanges::default(),
            )
            .is_err()
    );
    assert_eq!(reopened.load_workspace().unwrap().unwrap(), accepted);
    assert_eq!(
        reopened.load_collab().unwrap().unwrap().version + 1,
        rejected_collab.version
    );
    let mut peer = fixture.node_with_store(
        "node-b",
        bus.clone(),
        fixture.revision.clone(),
        reopened.clone(),
    );
    let mut receiver = peer.realtime().subscribe();
    peer.cluster_pull_events().unwrap();
    assert!(matches!(
        receiver.try_recv().expect("deliver the committed event after restart"),
        ServerMessage::Change { change } if change.page_id == page.id
    ));
    let delivered = bus.resume(workspace_id, 0, 2).unwrap();
    assert_eq!(
        delivered.events[0].publication_id.as_ref(),
        Some(&pending[0].id)
    );
    assert!(
        reopened
            .pending_cluster_publications(workspace_id, 2)
            .unwrap()
            .is_empty()
    );
    drop(peer);
    drop(reopened);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cluster_publication_retry_reuses_sequence_after_acknowledgment_failure() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    let workspace_id = &fixture.workspace.settings.id;
    fixture
        .store
        .fail_acknowledgment
        .store(true, Ordering::SeqCst);
    assert_eq!(node.handle(&create_cluster_page(&token)).status, 201);
    let published = fixture.events.resume(workspace_id, 0, 10).unwrap();
    assert_eq!(published.events.len(), 1);
    assert!(node.cluster_pull_events().is_err());
    assert_eq!(
        fixture.events.latest_seq(workspace_id).unwrap(),
        published.latest_seq
    );

    fixture
        .store
        .fail_acknowledgment
        .store(false, Ordering::SeqCst);
    node.cluster_pull_events().unwrap();
    assert_eq!(node.handle(&create_cluster_page(&token)).status, 201);
    let later = fixture.events.resume(workspace_id, 0, 10).unwrap();
    assert_eq!(later.events.len(), 2);
    assert_eq!(later.events[0], published.events[0]);
    assert_ne!(
        later.events[0].publication_id,
        later.events[1].publication_id
    );
    assert!(
        fixture
            .store
            .pending_cluster_publications(workspace_id, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn keyed_cluster_write_reconciles_after_response_loss_and_restart() {
    let fixture = ClusterFixture::new();
    let dir = common::temp_dir("cluster-mutation-receipt");
    let path = dir.join("shared.sqlite");
    let store = SqliteStore::open(&path).unwrap();
    store
        .persist_snapshots(&fixture.workspace, &fixture.collab)
        .unwrap();
    let mut node = fixture.node_with_store(
        "node-a",
        fixture.events.clone(),
        fixture.revision.clone(),
        store,
    );
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    let key = "41a7bc41-a30c-4970-91b4-fb423b36b055";
    let body = serde_json::json!({"title": "Keyed workspace write", "icon": ""}).to_string();
    let request =
        v2(&token, Method::Post, "/api/v2/pages", Some(body)).with_header("Idempotency-Key", key);
    node.simulate_write_timeout(true);
    let timeout = node.handle(&request);
    assert_eq!(timeout.status, 503, "{}", timeout.body);
    let published = fixture
        .events
        .latest_seq(&fixture.workspace.settings.id)
        .unwrap();
    drop(node);

    let store = SqliteStore::open(&path).unwrap();
    let persisted = store.load_workspace().unwrap().unwrap();
    let mut restarted = fixture.node_with_store(
        "node-b",
        fixture.events.clone(),
        fixture.revision.clone(),
        store.clone(),
    );
    let replay = restarted.handle(&request);
    assert_eq!(replay.status, 200, "{}", replay.body);
    let receipt: serde_json::Value = response_data(&replay);
    assert_eq!(receipt["mutation_id"], key);
    assert_eq!(receipt["workspace_revision"], persisted.version);
    assert_eq!(store.load_workspace().unwrap().unwrap(), persisted);
    assert!(
        store
            .cluster_mutation_outcome(&fixture.workspace.settings.id, "m-guest-1", key)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        fixture
            .events
            .latest_seq(&fixture.workspace.settings.id)
            .unwrap(),
        published
    );

    let different = v2(
        &token,
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Different write", "icon": ""}).to_string()),
    )
    .with_header("Idempotency-Key", key);
    assert_eq!(restarted.handle(&different).status, 409);
    drop(restarted);
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn keyed_cluster_write_distinguishes_rollback_from_lost_commit_acknowledgment() {
    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    let token = login(&mut node, "owner@workspace.local", "cluster-secret");
    let id = "caae94bc-b7bb-4b01-a27c-eeebbd035066";
    let body = serde_json::json!({"title": "Uncertain commit", "icon": ""}).to_string();
    let request =
        v2(&token, Method::Post, "/api/v2/pages", Some(body)).with_header("Idempotency-Key", id);
    let workspace_id = &fixture.workspace.settings.id;
    fixture.store.fail_snapshots.store(true, Ordering::SeqCst);
    assert_eq!(node.handle(&request).status, 500);
    assert!(
        fixture
            .store
            .cluster_mutation_outcome(workspace_id, "m-owner", id)
            .unwrap()
            .is_none()
    );

    fixture.store.fail_snapshots.store(false, Ordering::SeqCst);
    fixture
        .store
        .fail_after_commit
        .store(true, Ordering::SeqCst);
    assert_eq!(node.handle(&request).status, 500);
    let outcome = fixture
        .store
        .cluster_mutation_outcome(workspace_id, "m-owner", id)
        .unwrap()
        .unwrap();
    let replayed = node.handle(&request);
    assert_eq!(replayed.status, 200, "{}", replayed.body);
    let workspace = WorkspaceStore::load(&fixture.store).unwrap().unwrap();
    assert_eq!(workspace.version, outcome.workspace_revision);
    assert_eq!(workspace.pages.len(), fixture.workspace.pages.len() + 1);
    assert_eq!(fixture.events.latest_seq(workspace_id).unwrap(), 1);
}

#[test]
fn two_node_crdt_updates_apply_remotely_and_converge() {
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    fn apply_doc(doc: &Doc, update: &[u8]) {
        let mut txn = doc.transact_mut();
        txn.apply_update(Update::decode_v1(update).expect("decodable update"))
            .expect("apply update");
    }
    fn insert(doc: &Doc, block_id: &str, index: usize, text: &str) -> Vec<u8> {
        let block = doc.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = doc.transact_mut();
        block.insert(&mut txn, index as u32, text);
        txn.encode_diff_v1(&StateVector::default())
    }

    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let token = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let page = node_a.workspace.page("p-home").unwrap().clone();
    let page_id = page.id.clone();
    let block_id = page.blocks[0].id.clone();

    let (initial_a, _) = node_a
        .cluster_crdt_sync(&page_id, None)
        .expect("seed node A");
    node_b
        .cluster_crdt_sync(&page_id, None)
        .expect("seed node B");
    let client_a = Doc::new();
    apply_doc(&client_a, &initial_a);
    let block = client_a.get_or_insert_text(format!("block:{block_id}"));
    let length = block.get_string(&client_a.transact()).len();
    let update_a = insert(&client_a, &block_id, length, " from A");
    node_a
        .cluster_apply_crdt_update(&page_id, &update_a, "m-owner")
        .expect("apply on A");
    let accepted = node_a.workspace.version;
    assert_eq!(
        node_a
            .cluster_apply_crdt_update(&page_id, &update_a, "m-owner")
            .unwrap(),
        update_a
    );
    assert_eq!(node_a.workspace.version, accepted);

    assert_eq!(
        node_b
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    let (sync_b, _) = node_b
        .cluster_crdt_sync(&page_id, None)
        .expect("sync node B");
    let replica_b = Doc::new();
    apply_doc(&replica_b, &sync_b);
    let text_b = replica_b
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&replica_b.transact());
    let text_a = client_a
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client_a.transact());
    assert_eq!(text_b, text_a);
    assert!(text_b.ends_with(" from A"));

    let update_b = insert(&replica_b, &block_id, 0, "B ");
    node_b
        .cluster_apply_crdt_update(&page_id, &update_b, "m-owner")
        .expect("apply on B");
    apply_doc(&client_a, &update_b);
    assert_eq!(
        node_a
            .handle(&v1(&token, Method::Get, "/api/pages", None))
            .status,
        200
    );
    let (sync_a, _) = node_a
        .cluster_crdt_sync(&page_id, None)
        .expect("sync node A");
    let replica_a = Doc::new();
    apply_doc(&replica_a, &sync_a);
    let text_a = replica_a
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&replica_a.transact());
    let expected = client_a
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client_a.transact());
    assert_eq!(text_a, expected);
    assert!(text_a.starts_with("B "));
}

#[test]
fn clustered_checkpoint_reset_propagates_to_peer_and_stale_clients() {
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, Transact, Update};

    fn apply_doc(doc: &Doc, update: &[u8]) {
        let mut txn = doc.transact_mut();
        txn.apply_update(Update::decode_v1(update).expect("decodable update"))
            .expect("apply update");
    }
    fn next_reset(
        receiver: &mut tokio::sync::broadcast::Receiver<ServerMessage>,
    ) -> (String, Vec<u8>, u64) {
        use base64::Engine;
        use base64::engine::general_purpose::STANDARD as BASE64;
        while let Ok(message) = receiver.try_recv() {
            if let ServerMessage::CrdtReset {
                page_id,
                update,
                generation,
            } = message
            {
                return (page_id, BASE64.decode(update).unwrap(), generation);
            }
        }
        panic!("expected a CrdtReset broadcast");
    }

    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let token = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let page_id = "p-home";
    let initial_b = node_b
        .cluster_crdt_sync_with_generation(page_id, None, None)
        .expect("seed node B");
    let initial_a = node_a
        .cluster_crdt_sync_with_generation(page_id, None, None)
        .expect("seed node A");
    assert_eq!(initial_a.generation, 0);
    let mut resets_a = node_a.realtime().subscribe();
    let mut resets_b = node_b.realtime().subscribe();
    node_a.set_crdt_checkpoint_history_ops(0);

    let mut page = node_a.workspace.page(page_id).unwrap().clone();
    page.title = "Clustered checkpoint".into();
    page.blocks[0].text = "Clustered body".into();
    let response = node_a.handle(&v1(
        &token,
        Method::Patch,
        &format!("/api/pages/{page_id}"),
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let (reset_page, reset_update, generation) = next_reset(&mut resets_a);
    assert_eq!(reset_page, page_id);
    assert!(generation > initial_a.generation);
    let reset_doc = Doc::new();
    apply_doc(&reset_doc, &reset_update);
    assert_eq!(
        reset_doc
            .get_or_insert_text("title")
            .get_string(&reset_doc.transact()),
        "Clustered checkpoint"
    );

    node_b.cluster_pull_events().expect("peer receives reseed");
    let (peer_page, peer_update, peer_generation) = next_reset(&mut resets_b);
    assert_eq!(peer_page, page_id);
    assert_eq!(peer_generation, generation);
    assert_eq!(peer_update, reset_update);
    let stale_sync = node_b
        .cluster_crdt_sync_with_generation(
            page_id,
            Some(&initial_b.state_vector),
            Some(initial_b.generation),
        )
        .expect("stale peer client sync");
    assert!(stale_sync.reset_required);
    assert_eq!(stale_sync.generation, generation);
    let fresh = Doc::new();
    apply_doc(&fresh, &stale_sync.update);
    assert_eq!(
        fresh
            .get_or_insert_text("title")
            .get_string(&fresh.transact()),
        "Clustered checkpoint"
    );
    assert_eq!(
        fresh
            .get_or_insert_text(format!("block:{}", page.blocks[0].id))
            .get_string(&fresh.transact()),
        "Clustered body"
    );
}

#[test]
fn paused_node_replays_rest_change_then_crdt_update_without_duplication() {
    use yrs::updates::decoder::Decode;
    use yrs::updates::encoder::Encode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    fn apply_doc(doc: &Doc, update: &[u8]) {
        let mut txn = doc.transact_mut();
        txn.apply_update(Update::decode_v1(update).expect("decodable update"))
            .expect("apply update");
    }
    fn insert(doc: &Doc, block_id: &str, index: usize, text: &str) -> Vec<u8> {
        let block = doc.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = doc.transact_mut();
        block.insert(&mut txn, index as u32, text);
        txn.encode_diff_v1(&StateVector::default())
    }

    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let token = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let page = node_a.workspace.page("p-home").unwrap().clone();
    let page_id = page.id.clone();
    let block_id = page.blocks[0].id.clone();

    // Both nodes have the same baseline CRDT document before node B pauses.
    let (seed_a, _) = node_a.cluster_crdt_sync(&page_id, None).expect("seed A");
    let (seed_b, _) = node_b.cluster_crdt_sync(&page_id, None).expect("seed B");
    assert_eq!(seed_a, seed_b);
    let baseline = Doc::new();
    apply_doc(&baseline, &seed_b);

    let mut edited = page.clone();
    edited.title = "REST changed before CRDT".into();
    edited.blocks[0].text = "Rest body".into();
    let response = node_a.handle(&v2(
        &token,
        Method::Patch,
        &format!("/api/v2/pages/{page_id}"),
        Some(serde_json::to_string(&edited).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);

    let (after_rest, _) = node_a
        .cluster_crdt_sync(&page_id, None)
        .expect("sync after REST");
    let writer = Doc::new();
    apply_doc(&writer, &after_rest);
    let length = writer
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&writer.transact())
        .len();
    let update = insert(&writer, &block_id, length, " plus ws");
    node_a
        .cluster_apply_crdt_update(&page_id, &update, "m-owner")
        .expect("apply CRDT update on A");

    // Node B catches up on both events together: Change then CrdtUpdate.
    let progress = node_b.cluster_pull_events().expect("pull both events");
    assert!(matches!(
        progress,
        ion_of_notes::cluster::ClusterEventProgress::Current { applied: 2 }
    ));

    let (_, vector_a) = node_a.cluster_crdt_sync(&page_id, None).expect("sync A");
    let (_, vector_b) = node_b.cluster_crdt_sync(&page_id, None).expect("sync B");
    assert_same_state_vector(&vector_a, &vector_b, "node documents must match exactly");

    let expected = "Rest body plus ws";
    let page_a = node_a.workspace.page(&page_id).unwrap().clone();
    let page_b = node_b.workspace.page(&page_id).unwrap().clone();
    assert_eq!(page_b.title, page_a.title);
    assert_eq!(page_b.blocks[0].text, expected);
    assert_eq!(page_a.blocks[0].text, expected);

    let baseline_vector = {
        let txn = baseline.transact();
        txn.state_vector().encode_v1()
    };
    let (catch_up, _) = node_b
        .cluster_crdt_sync(&page_id, Some(&baseline_vector))
        .expect("sync baseline client");
    apply_doc(&baseline, &catch_up);
    assert_eq!(
        baseline
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&baseline.transact()),
        expected
    );
    assert_eq!(
        baseline
            .get_or_insert_text("title")
            .get_string(&baseline.transact()),
        "REST changed before CRDT"
    );
}

#[test]
fn origin_without_crdt_document_preserves_peer_history_on_rest_and_workspace_replace() {
    use yrs::updates::decoder::Decode;
    use yrs::updates::encoder::Encode;
    use yrs::{Doc, GetString, ReadTxn, Transact, Update};

    fn apply_doc(doc: &Doc, update: &[u8]) {
        let mut txn = doc.transact_mut();
        txn.apply_update(Update::decode_v1(update).expect("decodable update"))
            .expect("apply update");
    }

    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let owner = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let page = node_a.workspace.page("p-home").unwrap().clone();
    let page_id = page.id.clone();
    let block_id = page.blocks[0].id.clone();

    // Only peer B has ever seeded this page.
    let (seed_b, _) = node_b.cluster_crdt_sync(&page_id, None).expect("seed B");
    let baseline = Doc::new();
    apply_doc(&baseline, &seed_b);

    let mut edited = page.clone();
    edited.title = "REST without origin doc".into();
    edited.blocks[0].text = "Peer keeps history".into();
    let patch = node_a.handle(&v2(
        &owner,
        Method::Patch,
        &format!("/api/v2/pages/{page_id}"),
        Some(serde_json::to_string(&edited).unwrap()),
    ));
    assert_eq!(patch.status, 200, "{}", patch.body);
    node_b
        .cluster_pull_events()
        .expect("B catches up REST change");

    let baseline_vector = {
        let txn = baseline.transact();
        txn.state_vector().encode_v1()
    };
    let (update, _) = node_b
        .cluster_crdt_sync(&page_id, Some(&baseline_vector))
        .expect("sync baseline after REST");
    apply_doc(&baseline, &update);
    assert_eq!(
        baseline
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&baseline.transact()),
        "Peer keeps history"
    );
    assert_eq!(
        baseline
            .get_or_insert_text("title")
            .get_string(&baseline.transact()),
        "REST without origin doc"
    );

    let mut replaced = node_a.workspace.clone();
    let replaced_page = replaced.page_mut(&page_id).unwrap();
    replaced_page.title = "Replaced without origin doc".into();
    replaced_page.blocks[0].text = "Peer keeps history after replace".into();
    let replace = node_a.handle(&v2(
        &owner,
        Method::Put,
        "/api/v2/workspace",
        Some(serde_json::to_string(&replaced).unwrap()),
    ));
    assert_eq!(replace.status, 200, "{}", replace.body);
    node_b
        .cluster_pull_events()
        .expect("B catches up workspace replace");

    let baseline_vector = {
        let txn = baseline.transact();
        txn.state_vector().encode_v1()
    };
    let (update, _) = node_b
        .cluster_crdt_sync(&page_id, Some(&baseline_vector))
        .expect("sync baseline after replace");
    apply_doc(&baseline, &update);
    assert_eq!(
        baseline
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&baseline.transact()),
        "Peer keeps history after replace"
    );
    assert_eq!(
        baseline
            .get_or_insert_text("title")
            .get_string(&baseline.transact()),
        "Replaced without origin doc"
    );
    assert_eq!(
        node_b.workspace.page(&page_id).unwrap().title,
        "Replaced without origin doc"
    );
}

fn apply_client_update(doc: &yrs::Doc, update: &[u8]) {
    use yrs::updates::decoder::Decode;
    use yrs::{Transact, Update};

    let mut txn = doc.transact_mut();
    txn.apply_update(Update::decode_v1(update).expect("decodable update"))
        .expect("apply update");
}

fn assert_same_state_vector(left: &[u8], right: &[u8], context: &str) {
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

fn run_missing_origin_replay(immediate: bool) {
    use yrs::updates::encoder::Encode;
    use yrs::{Doc, GetString, ReadTxn, Text, Transact};

    let fixture = ClusterFixture::new();
    let mut node_a = fixture.node("node-a");
    let mut node_b = fixture.node("node-b");
    let owner = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let page = node_a.workspace.page("p-home").unwrap().clone();
    let page_id = page.id.clone();
    let block_id = page.blocks[0].id.clone();

    // Only node B has ever seeded this page.
    let (seed_b, _) = node_b.cluster_crdt_sync(&page_id, None).expect("seed B");
    let baseline = Doc::new();
    apply_client_update(&baseline, &seed_b);
    let baseline_vector = {
        let txn = baseline.transact();
        txn.state_vector().encode_v1()
    };

    let mut edited = page.clone();
    edited.title = "REST changed without origin".into();
    edited.blocks[0].text = "Rest body".into();
    let patch = node_a.handle(&v2(
        &owner,
        Method::Patch,
        &format!("/api/v2/pages/{page_id}"),
        Some(serde_json::to_string(&edited).unwrap()),
    ));
    assert_eq!(patch.status, 200, "{}", patch.body);
    if immediate {
        node_b
            .cluster_pull_events()
            .expect("B catches up REST change immediately");
    }

    // Node A lazily initializes only after its REST replacement, then edits.
    let (after_rest, _) = node_a
        .cluster_crdt_sync(&page_id, None)
        .expect("lazy sync on A");
    let writer = Doc::new();
    apply_client_update(&writer, &after_rest);
    let length = writer
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&writer.transact())
        .len();
    let update = {
        let block = writer.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = writer.transact_mut();
        block.insert(&mut txn, length as u32, " plus ws");
        txn.encode_diff_v1(&yrs::StateVector::default())
    };
    node_a
        .cluster_apply_crdt_update(&page_id, &update, "m-owner")
        .expect("apply CRDT update on A");

    node_b
        .cluster_pull_events()
        .expect("B catches up CRDT update");
    let expected = "Rest body plus ws";
    assert_eq!(
        node_a.workspace.page(&page_id).unwrap().blocks[0].text,
        expected,
        "immediate={immediate}: origin projection"
    );
    assert_eq!(
        node_b.workspace.page(&page_id).unwrap().blocks[0].text,
        expected,
        "immediate={immediate}: peer projection"
    );
    assert_eq!(
        node_b.workspace.page(&page_id).unwrap().title,
        "REST changed without origin",
        "immediate={immediate}: peer title"
    );

    let (_, vector_a) = node_a.cluster_crdt_sync(&page_id, None).expect("sync A");
    let (peer_sync, vector_b) = node_b.cluster_crdt_sync(&page_id, None).expect("sync B");
    assert_same_state_vector(
        &vector_a,
        &vector_b,
        &format!("immediate={immediate}: node documents must match exactly"),
    );

    // A returning client holding the old state vector converges without copies.
    let (catch_up, _) = node_b
        .cluster_crdt_sync(&page_id, Some(&baseline_vector))
        .expect("sync baseline client");
    apply_client_update(&baseline, &catch_up);
    assert_eq!(
        baseline
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&baseline.transact()),
        expected,
        "immediate={immediate}: returning client body"
    );
    assert_eq!(
        baseline
            .get_or_insert_text("title")
            .get_string(&baseline.transact()),
        "REST changed without origin",
        "immediate={immediate}: returning client title"
    );

    // A subsequent edit on the peer must persist the exact editable text.
    let replica_b = Doc::new();
    apply_client_update(&replica_b, &peer_sync);
    let peer_update = {
        let block = replica_b.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = replica_b.transact_mut();
        block.insert(&mut txn, 0, "B ");
        txn.encode_diff_v1(&yrs::StateVector::default())
    };
    node_b
        .cluster_apply_crdt_update(&page_id, &peer_update, "m-owner")
        .expect("apply peer edit on B");
    node_a
        .cluster_pull_events()
        .expect("A catches up peer edit");
    let final_text = "B Rest body plus ws";
    assert_eq!(
        node_b.workspace.page(&page_id).unwrap().blocks[0].text,
        final_text,
        "immediate={immediate}: peer edit projection"
    );
    assert_eq!(
        node_a.workspace.page(&page_id).unwrap().blocks[0].text,
        final_text,
        "immediate={immediate}: origin sees peer edit"
    );
    let stored = fixture
        .store
        .workspace
        .lock()
        .unwrap()
        .clone()
        .expect("stored workspace");
    assert_eq!(
        stored.page(&page_id).unwrap().blocks[0].text,
        final_text,
        "immediate={immediate}: persisted shared workspace"
    );
    let (_, final_vector_a) = node_a.cluster_crdt_sync(&page_id, None).expect("sync A");
    let (_, final_vector_b) = node_b.cluster_crdt_sync(&page_id, None).expect("sync B");
    assert_same_state_vector(
        &final_vector_a,
        &final_vector_b,
        &format!("immediate={immediate}: peer edit keeps node documents identical"),
    );

    // A newly initialized node and repeated syncs stay exact and idempotent.
    let mut node_c = fixture.node("node-c");
    let (sync_c, vector_c) = node_c
        .cluster_crdt_sync(&page_id, None)
        .expect("third node initializes");
    assert_same_state_vector(
        &vector_c,
        &final_vector_b,
        &format!("immediate={immediate}: third node generation"),
    );
    let client_c = Doc::new();
    apply_client_update(&client_c, &sync_c);
    assert_eq!(
        client_c
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&client_c.transact()),
        final_text,
        "immediate={immediate}: third node content"
    );
    let (repeated, vector_c2) = node_c
        .cluster_crdt_sync(&page_id, None)
        .expect("repeated sync");
    assert_same_state_vector(&vector_c2, &vector_c, "repeated sync is idempotent");
    assert!(!repeated.is_empty(), "a full sync still carries the state");
}

#[test]
fn missing_origin_rest_then_crdt_replay_converges_when_immediate() {
    run_missing_origin_replay(true);
}

#[test]
fn missing_origin_rest_then_crdt_replay_converges_when_delayed() {
    run_missing_origin_replay(false);
}

#[test]
fn clustered_crdt_update_waits_for_shared_lease_and_commits_revision() {
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    let fixture = ClusterFixture::new();
    let mut node = fixture.node("node-a");
    login(&mut node, "owner@workspace.local", "cluster-secret");
    let page = node.workspace.page("p-home").unwrap().clone();
    let page_id = page.id.clone();
    let block_id = page.blocks[0].id.clone();
    let (initial, _) = node.cluster_crdt_sync(&page_id, None).expect("seed crdt");
    let client = Doc::new();
    {
        let mut txn = client.transact_mut();
        txn.apply_update(Update::decode_v1(&initial).unwrap())
            .unwrap();
    }
    let length = client
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&client.transact())
        .len();
    let update = {
        let block = client.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = client.transact_mut();
        block.insert(&mut txn, length as u32, " leased");
        txn.encode_diff_v1(&StateVector::default())
    };
    let workspace_id = fixture.workspace.settings.id.clone();
    let lease = fixture
        .revision
        .acquire(&workspace_id, "other-node", Duration::from_secs(2))
        .expect("held lease");
    let server = Arc::new(Mutex::new(node));
    let shared = Arc::clone(&server);
    let worker = std::thread::spawn(move || {
        shared
            .lock()
            .unwrap()
            .cluster_apply_crdt_update(&page_id, &update, "m-owner")
    });
    std::thread::sleep(Duration::from_millis(180));
    assert!(!worker.is_finished(), "update must wait for the lease");
    drop(lease);
    let merged = worker.join().unwrap().expect("update after lease release");
    assert!(!merged.is_empty());
    assert_eq!(
        fixture.revision.revision(&workspace_id).unwrap(),
        server.lock().unwrap().workspace.version
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_crdt_rechecks_revoked_page_shares_after_cluster_reload() {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use futures_util::{SinkExt, StreamExt};
    use ion_of_notes::server::realtime::{ClientMessage, ServerMessage};
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::Message as WsMessage;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::http::HeaderValue;

    let fixture = ClusterFixture::new();
    let workspace_id = fixture.workspace.settings.id.clone();
    let mut node_a = fixture.node("node-a");
    let owner = login(&mut node_a, "owner@workspace.local", "cluster-secret");
    let guest = login(&mut node_a, "alex@workspace.local", "guest-secret");
    let server_b = Arc::new(Mutex::new(fixture.node("node-b")));
    let (base, handle) = common::start_loopback(router_with_server(Arc::clone(&server_b))).await;
    let ws_url = format!(
        "{}/ws/workspace/{workspace_id}",
        base.replacen("http://", "ws://", 1)
    );
    let mut request = ws_url.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {guest}")).unwrap(),
    );
    let (mut socket, _) = connect_async(request).await.expect("connect ws");
    type Socket = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;
    async fn next_message(socket: &mut Socket) -> ServerMessage {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
        loop {
            let message = tokio::time::timeout_at(deadline, socket.next())
                .await
                .expect("ws message timeout")
                .expect("socket closed")
                .expect("socket error");
            if let WsMessage::Text(text) = message {
                return serde_json::from_str(text.as_str()).unwrap();
            }
        }
    }
    loop {
        if let ServerMessage::Ready { .. } = next_message(&mut socket).await {
            break;
        }
    }
    socket
        .send(WsMessage::Text(
            serde_json::to_string(&ClientMessage::CrdtSync {
                page_id: "p-home".into(),
                state_vector: None,
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let first_update = loop {
        match next_message(&mut socket).await {
            ServerMessage::CrdtSync { update, .. } => break update,
            ServerMessage::Error { .. } => panic!("initial crdt sync must be authorized"),
            _ => {}
        }
    };
    assert!(!first_update.is_empty());

    let denied = Share {
        page_id: "p-home".into(),
        subject: "m-guest-1".into(),
        access: Access::None,
    };
    let revoked = node_a.handle(&v1(
        &owner,
        Method::Put,
        "/api/shares",
        Some(serde_json::to_string(&denied).unwrap()),
    ));
    assert_eq!(revoked.status, 200, "{}", revoked.body);

    socket
        .send(WsMessage::Text(
            serde_json::to_string(&ClientMessage::CrdtSync {
                page_id: "p-home".into(),
                state_vector: None,
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let rejected = loop {
        match next_message(&mut socket).await {
            ServerMessage::Error { code, message } => break (code, message),
            ServerMessage::CrdtSync { .. } => panic!("revoked page text leaked over websocket"),
            _ => {}
        }
    };
    assert_eq!(rejected.0, "crdt_error");
    assert!(rejected.1.contains("not allowed"), "{}", rejected.1);

    socket
        .send(WsMessage::Text(
            serde_json::to_string(&ClientMessage::CrdtUpdate {
                page_id: "p-home".into(),
                update: BASE64.encode(b"not-a-valid-update"),
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let update_rejected = loop {
        match next_message(&mut socket).await {
            ServerMessage::Error { code, message } => break (code, message),
            ServerMessage::CrdtUpdate { .. } => panic!("revoked update applied over websocket"),
            _ => {}
        }
    };
    assert_eq!(update_rejected.0, "crdt_error");
    assert!(
        update_rejected.1.contains("update content capability"),
        "{}",
        update_rejected.1
    );
    handle.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_crdt_respects_lease_and_revoked_sessions() {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use futures_util::{SinkExt, StreamExt};
    use ion_of_notes::server::realtime::{ClientMessage, ServerMessage};
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::Message as WsMessage;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::http::HeaderValue;
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    let fixture = ClusterFixture::new();
    let workspace_id = fixture.workspace.settings.id.clone();
    let server = Arc::new(Mutex::new(fixture.node("node-a")));
    let (base, handle) = common::start_loopback(router_with_server(Arc::clone(&server))).await;
    let login_base = base.clone();
    let token = tokio::task::spawn_blocking(move || {
        remote_login(&login_base, "owner@workspace.local", "cluster-secret")
            .expect("login")
            .token
    })
    .await
    .unwrap();
    let ws_url = format!(
        "{}/ws/workspace/{workspace_id}",
        base.replacen("http://", "ws://", 1)
    );
    let mut request = ws_url.into_client_request().unwrap();
    request.headers_mut().insert(
        "authorization",
        HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
    );
    let (mut socket, _) = connect_async(request).await.expect("connect ws");

    type Socket = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;
    async fn next_message(socket: &mut Socket) -> ServerMessage {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
        loop {
            let message = tokio::time::timeout_at(deadline, socket.next())
                .await
                .expect("ws message timeout")
                .expect("socket closed")
                .expect("socket error");
            if let WsMessage::Text(text) = message {
                return serde_json::from_str(text.as_str()).unwrap();
            }
        }
    }
    loop {
        if let ServerMessage::Ready { .. } = next_message(&mut socket).await {
            break;
        }
    }
    socket
        .send(WsMessage::Text(
            serde_json::to_string(&ClientMessage::CrdtSync {
                page_id: "p-home".into(),
                state_vector: None,
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let initial = loop {
        if let ServerMessage::CrdtSync { update, .. } = next_message(&mut socket).await {
            break BASE64.decode(update).unwrap();
        }
    };
    let block_id = server
        .lock()
        .unwrap()
        .workspace
        .page("p-home")
        .unwrap()
        .blocks[0]
        .id
        .clone();
    let doc = Doc::new();
    {
        let mut txn = doc.transact_mut();
        txn.apply_update(Update::decode_v1(&initial).unwrap())
            .unwrap();
    }
    let length = doc
        .get_or_insert_text(format!("block:{block_id}"))
        .get_string(&doc.transact())
        .len();
    let update = {
        let text = doc.get_or_insert_text(format!("block:{block_id}"));
        let mut txn = doc.transact_mut();
        text.insert(&mut txn, length as u32, " ws");
        txn.encode_diff_v1(&StateVector::default())
    };

    let lease = fixture
        .revision
        .acquire(&workspace_id, "other-node", Duration::from_secs(2))
        .expect("held lease");
    socket
        .send(WsMessage::Text(
            serde_json::to_string(&ClientMessage::CrdtUpdate {
                page_id: "p-home".into(),
                update: BASE64.encode(&update),
                generation: None,
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        fixture.revision.revision(&workspace_id).unwrap(),
        0,
        "ws CRDT update must wait for the shared workspace lease"
    );
    drop(lease);
    let merged = loop {
        if let ServerMessage::CrdtUpdate { page_id, update } = next_message(&mut socket).await
            && page_id == "p-home"
        {
            break BASE64.decode(update).unwrap();
        }
    };
    assert!(!merged.is_empty());
    let expected_revision = {
        let guard = server.lock().unwrap();
        assert!(
            guard.workspace.page("p-home").unwrap().blocks[0]
                .text
                .ends_with(" ws")
        );
        guard.workspace.version
    };
    assert_eq!(
        fixture.revision.revision(&workspace_id).unwrap(),
        expected_revision
    );

    let mut node_b = fixture.node("node-b");
    let logout = node_b.handle(&v2(&token, Method::Post, "/api/v2/auth/logout", None));
    assert_eq!(logout.status, 200, "{}", logout.body);
    socket
        .send(WsMessage::Text(
            serde_json::to_string(&ClientMessage::Ping).unwrap().into(),
        ))
        .await
        .unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(4), async {
        loop {
            match socket.next().await {
                None | Some(Ok(WsMessage::Close(_))) | Some(Err(_)) => return true,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(closed, "revoked session socket must close");
    handle.abort();
}

#[test]
fn in_memory_publication_identities_are_bounded_by_time_and_count() {
    let event = |reason: &str| ClusterEvent::AccessChanged {
        node_id: "node-a".into(),
        reason: reason.into(),
    };
    let record = |id: &str| ClusterPublication {
        id: id.into(),
        event: event(id),
    };

    let bus = InMemoryEventBus::new(4)
        .with_publication_retention(Duration::from_millis(1))
        .with_publication_identity_limit(16);
    assert_eq!(bus.publish_record("ws-retain", &record("old")).unwrap(), 1);
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(
        bus.publish_record("ws-retain", &record("trigger")).unwrap(),
        2
    );
    assert_eq!(
        bus.publish_record("ws-retain", &record("old")).unwrap(),
        3,
        "expired identity must be treated as a new publication"
    );

    let limited = InMemoryEventBus::new(4)
        .with_publication_retention(Duration::from_secs(3600))
        .with_publication_identity_limit(2);
    assert_eq!(limited.publish_record("ws-limit", &record("a")).unwrap(), 1);
    assert_eq!(limited.publish_record("ws-limit", &record("b")).unwrap(), 2);
    assert_eq!(limited.publish_record("ws-limit", &record("c")).unwrap(), 3);
    assert_eq!(limited.publish_record("ws-limit", &record("d")).unwrap(), 4);
    assert_eq!(
        limited.publish_record("ws-limit", &record("a")).unwrap(),
        5,
        "identity limit must evict the oldest mapping"
    );
    assert_eq!(
        limited.publish_record("ws-limit", &record("d")).unwrap(),
        4,
        "newest identity remains deduplicated"
    );
    assert_eq!(
        limited.publish_record("ws-limit", &record("c")).unwrap(),
        6,
        "identity evicted by the bounded map is treated as a new publication"
    );
}
