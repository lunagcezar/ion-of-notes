//! Persistence integrity tests for atomic workspace/collab commits (spec-074).

mod common;

use ion_of_notes::client::Client;
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::Workspace;
use ion_of_notes::server::{ApiRequest, Method, RequestTransport, WorkspaceServer};
use ion_of_notes::store::sqlite::SqliteStore;
use ion_of_notes::store::{CollabStore, JsonStore, SnapshotStore, WorkspaceStore};
use std::io;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct MemorySnapshotStore {
    state: Arc<Mutex<(Workspace, CollabState)>>,
    fail: Arc<Mutex<bool>>,
}

impl MemorySnapshotStore {
    fn new(workspace: Workspace, collab: CollabState) -> Self {
        Self {
            state: Arc::new(Mutex::new((workspace, collab))),
            fail: Arc::new(Mutex::new(false)),
        }
    }

    fn set_fail(&self, fail: bool) {
        *self.fail.lock().expect("lock") = fail;
    }

    fn state(&self) -> (Workspace, CollabState) {
        self.state.lock().expect("lock").clone()
    }
}

impl WorkspaceStore for MemorySnapshotStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        self.state.lock().expect("lock").0 = workspace.clone();
        Ok(())
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        Ok(Some(self.state.lock().expect("lock").0.clone()))
    }
}

impl CollabStore for MemorySnapshotStore {
    fn persist(&self, collab: &CollabState) -> io::Result<()> {
        self.state.lock().expect("lock").1 = collab.clone();
        Ok(())
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        Ok(Some(self.state.lock().expect("lock").1.clone()))
    }
}

impl SnapshotStore for MemorySnapshotStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        if *self.fail.lock().expect("lock") {
            return Err(io::Error::other("injected snapshot failure"));
        }
        let mut state = self.state.lock().expect("lock");
        state.0 = workspace.clone();
        state.1 = collab.clone();
        Ok(())
    }
}

fn server_with_snapshot_store(
    workspace: Workspace,
    collab: CollabState,
) -> (WorkspaceServer, MemorySnapshotStore) {
    let store = MemorySnapshotStore::new(workspace.clone(), collab.clone());
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store.clone());
    (server, store)
}

#[test]
fn atomic_snapshot_store_receives_both_documents() {
    let (mut server, store) =
        server_with_snapshot_store(Workspace::seed("atomic"), CollabState::new());
    let request = ApiRequest::new(
        Method::Post,
        "/api/pages",
        Some(common::page_draft_json("Saved atomically", None)),
    );
    let response = server.handle(&request);
    assert_eq!(response.status, 201);

    let (workspace, collab) = store.state();
    assert!(
        workspace
            .pages
            .iter()
            .any(|page| page.title == "Saved atomically")
    );
    assert!(!collab.changes.is_empty());
}

#[test]
fn failed_snapshot_write_reloads_the_last_durable_state() {
    let (mut server, store) =
        server_with_snapshot_store(Workspace::seed("atomic"), CollabState::new());
    store.set_fail(true);
    let request = ApiRequest::new(
        Method::Post,
        "/api/pages",
        Some(common::page_draft_json("Lost page", None)),
    );
    let response = server.handle(&request);
    assert_eq!(response.status, 500);
    assert!(
        server
            .workspace
            .pages
            .iter()
            .all(|page| page.title != "Lost page"),
        "failed persistence must not leave the page in memory"
    );
}

#[test]
fn sqlite_persist_snapshots_roundtrips_both_documents() {
    let db = common::temp_path("atomic-sqlite", "sqlite3");
    common::remove(&db);
    let store = SqliteStore::open(&db).expect("open");
    let workspace = Workspace::seed("atomic-sqlite");
    let collab = CollabState::new();

    store
        .persist_snapshots(&workspace, &collab)
        .expect("persist snapshots");

    assert_eq!(
        store.load_workspace().expect("workspace").expect("present"),
        workspace
    );
    assert_eq!(
        store.load_collab().expect("collab").expect("present"),
        collab
    );
    common::remove(&db);
}

#[test]
fn background_persistence_flushes_a_page_commit_off_the_caller_thread() {
    let path = common::temp_path("async-persist", "json");
    common::remove(&path);
    let mut server =
        WorkspaceServer::with_store(Workspace::seed("async-persist"), JsonStore::new(&path));
    server.enable_async_persistence();
    let mut client = Client::new(server);
    let mut page = client.get_page("p-home").unwrap();
    page.title = "Async title".to_string();
    client.update_page(&page).unwrap();
    assert_eq!(client.api().async_persistence_failures(), 0);
    assert!(client.api().flush_persistence().unwrap().is_some());
    let loaded = JsonStore::new(&path).load().unwrap().unwrap();
    assert_eq!(loaded.page("p-home").unwrap().title, "Async title");
    common::remove(&path);
}

struct GatedStore {
    inner: MemorySnapshotStore,
    first_write: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    started: std::sync::mpsc::Sender<String>,
}

impl WorkspaceStore for GatedStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        let gate = self.first_write.lock().unwrap().take();
        self.started
            .send(workspace.page("p-home").unwrap().title.clone())
            .unwrap();
        if let Some(gate) = gate {
            gate.recv().unwrap();
        }
        WorkspaceStore::persist(&self.inner, workspace)
    }
}

#[test]
fn saturated_persistence_preserves_edit_order_through_shutdown() {
    use std::sync::mpsc::{channel, sync_channel};
    use std::time::Duration;

    let workspace = Workspace::seed("ordered");
    let collab = CollabState::new();
    let durable = MemorySnapshotStore::new(workspace.clone(), collab.clone());
    let (release, paused) = sync_channel(0);
    let (started, writes) = channel();
    let store = GatedStore {
        inner: durable.clone(),
        first_write: Mutex::new(Some(paused)),
        started,
    };
    let mut server = WorkspaceServer::with_stores(workspace, collab, store, durable.clone());
    server.enable_async_persistence();
    let (filling, queue_full) = channel();

    let editing = std::thread::spawn(move || {
        let mut client = Client::new(server);
        let mut page = client.get_page("p-home").unwrap();
        for edit in 0..66 {
            if edit == 65 {
                filling.send(()).unwrap();
            }
            page.title = format!("Edit {edit}");
            page = client.update_page(&page).unwrap();
        }
    });

    assert_eq!(
        writes.recv_timeout(Duration::from_secs(5)).unwrap(),
        "Edit 0"
    );
    queue_full.recv_timeout(Duration::from_secs(5)).unwrap();
    let overtaking = writes.recv_timeout(Duration::from_millis(250)).ok();
    release.send(()).unwrap();
    editing.join().unwrap();

    let persisted: Vec<_> = overtaking.into_iter().chain(writes.try_iter()).collect();
    let expected: Vec<_> = (1..66).map(|edit| format!("Edit {edit}")).collect();
    assert_eq!(persisted, expected);
    let (workspace, collab) = durable.state();
    let restarted = WorkspaceServer::with_stores(workspace, collab, durable.clone(), durable);
    assert_eq!(
        Client::new(restarted).get_page("p-home").unwrap().title,
        "Edit 65"
    );
}

#[test]
fn saturated_writer_exposes_admission_without_waiting_for_storage() {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    let workspace = Workspace::seed("admission");
    let collab = CollabState::new();
    let durable = MemorySnapshotStore::new(workspace.clone(), collab.clone());
    let (release, paused) = channel();
    let (started, writes) = channel();
    let store = GatedStore {
        inner: durable.clone(),
        first_write: Mutex::new(Some(paused)),
        started,
    };
    let mut server = WorkspaceServer::with_stores(workspace, collab, store, durable);
    server.enable_async_persistence();
    let capacity = server.persistence_write_slots();
    assert!(capacity > 0);
    let mut client = Client::new(server);
    let mut page = client.get_page("p-home").unwrap();
    page.title = "Active write".into();
    page = client.update_page(&page).unwrap();
    assert_eq!(
        writes.recv_timeout(Duration::from_secs(5)).unwrap(),
        "Active write"
    );

    for edit in 0..capacity {
        page.title = format!("Queued {edit}");
        page = client.update_page(&page).unwrap();
    }
    assert_eq!(client.api().persistence_write_slots(), 0);
    release.send(()).unwrap();
    assert!(client.api().flush_persistence().unwrap().is_some());
    assert_eq!(client.api().persistence_write_slots(), capacity);
}

#[test]
fn async_keyed_mutation_does_not_publish_a_receipt_before_durable_commit() {
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::server::{API_VERSION, ApiResponse};
    use ion_of_notes::store::SqliteStore;

    let dir = common::temp_dir("async-keyed-durable");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("async-keyed-durable");
    let collab = CollabState::new();
    let seed_store = SqliteStore::open(&db).expect("seed store");
    seed_store
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = || {
        let store = SqliteStore::open(&db).expect("store");
        let workspace = store.load_workspace().expect("load").expect("workspace");
        let collab = store.load_collab().expect("load").expect("collab");
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server.enable_async_persistence();
        server
    };
    let key = "8b7a6c5d-4e3f-4a2b-9c1d-000000000021";
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Async durable page", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", key);

    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    admin
        .execute_batch(
            "CREATE TRIGGER fail_outcome BEFORE INSERT ON cluster_mutations
             WHEN NEW.mutation_id NOT LIKE 'idempotent:%'
             BEGIN SELECT RAISE(ABORT, 'outcome failed'); END;",
        )
        .expect("install outcome failure");
    let mut server = open();
    let failed = server.handle(&request);
    assert!(
        !(200..300).contains(&failed.status),
        "an async mutation whose outcome failed must not report success: {}",
        failed.body
    );
    assert!(
        server.flush_persistence().is_err(),
        "the failed background write must be observable"
    );
    let persisted = SqliteStore::open(&db)
        .expect("inspect")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Async durable page")
            .count(),
        0,
        "no page should be durable after the failed transaction"
    );

    admin
        .execute_batch("DROP TRIGGER fail_outcome;")
        .expect("remove outcome failure");
    let retry: ApiResponse = server.handle(&request);
    assert!(
        (200..300).contains(&retry.status),
        "same-server retry after failure must create the page: {}",
        retry.body
    );
    drop(server);
    let mut restarted = open();
    let replay: ApiResponse = restarted.handle(&request);
    assert!(
        (200..300).contains(&replay.status),
        "restart replay must succeed: {}",
        replay.body
    );
    drop(restarted);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Async durable page")
            .count(),
        1,
        "retry must persist exactly one page"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[derive(Clone)]
struct FlakyLoadStore {
    inner: SqliteStore,
    fail_workspace_loads: Arc<std::sync::atomic::AtomicUsize>,
    fail_collab_loads: Arc<std::sync::atomic::AtomicUsize>,
    empty_workspace_loads: Arc<std::sync::atomic::AtomicUsize>,
}

impl WorkspaceStore for FlakyLoadStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        WorkspaceStore::persist(&self.inner, workspace)
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        if self
            .fail_workspace_loads
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
        {
            self.fail_workspace_loads
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            return Err(io::Error::other("injected workspace reload failure"));
        }
        if self
            .empty_workspace_loads
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
        {
            self.empty_workspace_loads
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            return Ok(None);
        }
        WorkspaceStore::load(&self.inner)
    }
}

impl CollabStore for FlakyLoadStore {
    fn persist(&self, state: &CollabState) -> io::Result<()> {
        CollabStore::persist(&self.inner, state)
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        if self
            .fail_collab_loads
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
        {
            self.fail_collab_loads
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            return Err(io::Error::other("injected collaboration reload failure"));
        }
        CollabStore::load(&self.inner)
    }
}

impl SnapshotStore for FlakyLoadStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        self.inner.persist_snapshots(workspace, collab)
    }

    fn persist_with_outcome(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: Option<&str>,
        block_id: Option<&str>,
        outcome: Option<&ion_of_notes::cluster::ClusterMutationOutcome>,
    ) -> io::Result<()> {
        self.inner
            .persist_with_outcome(workspace, collab, page_id, block_id, outcome)
    }

    fn load_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<ion_of_notes::cluster::ClusterMutationOutcome>> {
        self.inner
            .load_mutation_outcome(workspace_id, member_id, mutation_id)
    }

    fn store_mutation_outcome(
        &self,
        workspace_id: &str,
        outcome: &ion_of_notes::cluster::ClusterMutationOutcome,
    ) -> io::Result<()> {
        self.inner.store_mutation_outcome(workspace_id, outcome)
    }

    fn load_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<ion_of_notes::store::StoredIdempotentResponse>> {
        self.inner
            .load_idempotent_response(workspace_id, member_id, mutation_id)
    }

    fn store_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
        response: &ion_of_notes::store::StoredIdempotentResponse,
    ) -> io::Result<()> {
        self.inner
            .store_idempotent_response(workspace_id, member_id, mutation_id, response)
    }

    fn delete_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<()> {
        self.inner
            .delete_idempotent_response(workspace_id, member_id, mutation_id)
    }

    fn prune_idempotent_responses(
        &self,
        workspace_id: &str,
        older_than_unix: u64,
    ) -> io::Result<usize> {
        self.inner
            .prune_idempotent_responses(workspace_id, older_than_unix)
    }
}

#[test]
fn failed_async_recovery_blocks_retries_until_a_coherent_reload_succeeds() {
    use ion_of_notes::server::{API_VERSION, ApiResponse};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let dir = common::temp_dir("async-recovery-fail-closed");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("async-recovery-fail-closed");
    let collab = CollabState::new();
    let seed = SqliteStore::open(&db).expect("seed store");
    seed.persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = |fail_workspace_loads: Arc<AtomicUsize>,
                fail_collab_loads: Arc<AtomicUsize>,
                empty_workspace_loads: Arc<AtomicUsize>| {
        let inner = SqliteStore::open(&db).expect("store");
        let store = FlakyLoadStore {
            inner,
            fail_workspace_loads,
            fail_collab_loads,
            empty_workspace_loads,
        };
        let workspace = store
            .inner
            .load_workspace()
            .expect("load")
            .expect("workspace");
        let collab = store.inner.load_collab().expect("load").expect("collab");
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server.enable_async_persistence();
        server
    };
    let key = "8b7a6c5d-4e3f-4a2b-9c1d-000000000031";
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Recovered once", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", key);
    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    admin
        .execute_batch(
            "CREATE TRIGGER fail_outcome BEFORE INSERT ON cluster_mutations
             WHEN NEW.mutation_id NOT LIKE 'idempotent:%'
             BEGIN SELECT RAISE(ABORT, 'outcome failed'); END;",
        )
        .expect("install outcome failure");

    let workspace_failures = Arc::new(AtomicUsize::new(1));
    let collab_failures = Arc::new(AtomicUsize::new(0));
    let empty_loads = Arc::new(AtomicUsize::new(0));
    let mut server = open(
        workspace_failures.clone(),
        collab_failures.clone(),
        empty_loads.clone(),
    );
    let failed: ApiResponse = server.handle(&request);
    assert_eq!(failed.status, 503, "{}", failed.body);
    assert!(
        server
            .workspace
            .pages
            .iter()
            .all(|page| page.title != "Recovered once"),
        "reload failure must keep the tainted mutation out of memory"
    );
    admin
        .execute_batch("DROP TRIGGER fail_outcome;")
        .expect("remove outcome failure");

    // While recovery is still incomplete, independent mutations must fail
    // closed instead of persisting the rolled-back state later.
    collab_failures.store(1, Ordering::SeqCst);
    let independent = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Blocked until recovered", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", "8b7a6c5d-4e3f-4a2b-9c1d-000000000032");
    let blocked: ApiResponse = server.handle(&independent);
    assert_eq!(blocked.status, 503, "{}", blocked.body);
    assert!(
        server
            .workspace
            .pages
            .iter()
            .all(|page| page.title != "Blocked until recovered")
    );

    empty_loads.store(1, Ordering::SeqCst);
    let retry: ApiResponse = server.handle(&request);
    assert_eq!(retry.status, 503, "{}", retry.body);
    let retry: ApiResponse = server.handle(&request);
    assert!(
        (200..300).contains(&retry.status),
        "retry after coherent reload must succeed: {}",
        retry.body
    );
    drop(server);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Recovered once")
            .count(),
        1,
        "the failed mutation must never be persisted twice"
    );
    assert!(
        persisted
            .pages
            .iter()
            .all(|page| page.title != "Blocked until recovered")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rejected_async_keyed_mutation_does_not_publish_realtime_effects() {
    use ion_of_notes::collab::{Change, ChangeOp};
    use ion_of_notes::server::API_VERSION;
    use ion_of_notes::server::realtime::ServerMessage;

    let (mut server, store) =
        server_with_snapshot_store(Workspace::seed("async-effects"), CollabState::new());
    server.enable_async_persistence();
    let mut realtime = server.realtime().subscribe();
    store.set_fail(true);
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Rejected effect", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", "8b7a6c5d-4e3f-4a2b-9c1d-000000000041");
    let failed = server.handle(&request);
    assert_eq!(failed.status, 503, "{}", failed.body);
    assert!(
        realtime.try_recv().is_err(),
        "a rolled-back mutation must not publish a realtime change"
    );

    store.set_fail(false);
    let retried = server.handle(&request);
    assert!(
        (200..300).contains(&retried.status),
        "retry after recovery must succeed: {}",
        retried.body
    );
    let envelope: serde_json::Value = serde_json::from_str(&retried.body).unwrap();
    let page_id = envelope["data"]["id"]
        .as_str()
        .expect("page id")
        .to_string();
    let mut changes = Vec::new();
    while let Ok(message) = realtime.try_recv() {
        if let ServerMessage::Change { change } = message {
            changes.push(change);
        }
    }
    assert_eq!(
        changes,
        vec![Change {
            seq: 1,
            page_id: page_id.clone(),
            op: ChangeOp::Create,
            actor: changes[0].actor.clone(),
            occurred_at: changes[0].occurred_at,
        }],
        "only the durable retry may publish one sequenced change"
    );
    assert!(
        server
            .workspace
            .pages
            .iter()
            .filter(|page| page.title == "Rejected effect")
            .count()
            == 1
    );
}

#[derive(Clone)]
struct CommitThenErrorStore {
    inner: SqliteStore,
    fail_after_commit: Arc<std::sync::atomic::AtomicUsize>,
    fail_workspace_loads: Arc<std::sync::atomic::AtomicUsize>,
    fail_response_outcomes: Arc<std::sync::atomic::AtomicUsize>,
    write_gate: Arc<Mutex<Option<std::sync::mpsc::Receiver<()>>>>,
    write_started: Arc<Mutex<Option<std::sync::mpsc::Sender<()>>>>,
    read_gate: Arc<Mutex<Option<std::sync::mpsc::Receiver<()>>>>,
    read_attempted: Arc<std::sync::atomic::AtomicBool>,
}

impl WorkspaceStore for CommitThenErrorStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        WorkspaceStore::persist(&self.inner, workspace)
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        self.read_attempted
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let read_gate = self.read_gate.lock().expect("read gate").take();
        if let Some(read_gate) = read_gate {
            let _ = read_gate.recv();
        }
        if self
            .fail_workspace_loads
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
        {
            self.fail_workspace_loads
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            return Err(io::Error::other("injected reload outage after commit"));
        }
        WorkspaceStore::load(&self.inner)
    }
}

impl CollabStore for CommitThenErrorStore {
    fn persist(&self, state: &CollabState) -> io::Result<()> {
        CollabStore::persist(&self.inner, state)
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        CollabStore::load(&self.inner)
    }
}

impl SnapshotStore for CommitThenErrorStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        self.inner.persist_snapshots(workspace, collab)
    }

    fn persist_with_outcome(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: Option<&str>,
        block_id: Option<&str>,
        outcome: Option<&ion_of_notes::cluster::ClusterMutationOutcome>,
    ) -> io::Result<()> {
        let gate = self.write_gate.lock().expect("gate").take();
        if let Some(gate) = gate {
            if let Some(started) = self.write_started.lock().expect("started").take() {
                let _ = started.send(());
            }
            let _ = gate.recv();
        }
        if outcome.is_some_and(|outcome| outcome.response.is_some())
            && self
                .fail_response_outcomes
                .load(std::sync::atomic::Ordering::SeqCst)
                > 0
        {
            self.fail_response_outcomes
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            return Err(io::Error::other("injected response-outcome failure"));
        }
        self.inner
            .persist_with_outcome(workspace, collab, page_id, block_id, outcome)?;
        if self
            .fail_after_commit
            .load(std::sync::atomic::Ordering::SeqCst)
            > 0
        {
            self.fail_after_commit
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            return Err(io::Error::other("injected lost commit acknowledgement"));
        }
        Ok(())
    }

    fn load_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<ion_of_notes::cluster::ClusterMutationOutcome>> {
        self.inner
            .load_mutation_outcome(workspace_id, member_id, mutation_id)
    }

    fn store_mutation_outcome(
        &self,
        workspace_id: &str,
        outcome: &ion_of_notes::cluster::ClusterMutationOutcome,
    ) -> io::Result<()> {
        self.inner.store_mutation_outcome(workspace_id, outcome)
    }

    fn load_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<Option<ion_of_notes::store::StoredIdempotentResponse>> {
        self.inner
            .load_idempotent_response(workspace_id, member_id, mutation_id)
    }

    fn store_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
        response: &ion_of_notes::store::StoredIdempotentResponse,
    ) -> io::Result<()> {
        self.inner
            .store_idempotent_response(workspace_id, member_id, mutation_id, response)
    }

    fn delete_idempotent_response(
        &self,
        workspace_id: &str,
        member_id: &str,
        mutation_id: &str,
    ) -> io::Result<()> {
        self.inner
            .delete_idempotent_response(workspace_id, member_id, mutation_id)
    }

    fn prune_idempotent_responses(
        &self,
        workspace_id: &str,
        older_than_unix: u64,
    ) -> io::Result<usize> {
        self.inner
            .prune_idempotent_responses(workspace_id, older_than_unix)
    }
}

#[test]
fn committed_async_write_with_lost_acknowledgement_recovers_without_blocking() {
    use ion_of_notes::server::{API_VERSION, ApiResponse};
    use std::sync::atomic::AtomicUsize;

    let dir = common::temp_dir("async-commit-lost-ack");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("async-commit-lost-ack");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = |fail_after_commit: Arc<AtomicUsize>, fail_loads: Arc<AtomicUsize>| {
        let inner = SqliteStore::open(&db).expect("store");
        let store = CommitThenErrorStore {
            inner,
            fail_after_commit,
            fail_workspace_loads: fail_loads,
            fail_response_outcomes: Arc::new(AtomicUsize::new(0)),
            write_gate: Arc::new(Mutex::new(None)),
            write_started: Arc::new(Mutex::new(None)),
            read_gate: Arc::new(Mutex::new(None)),
            read_attempted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let workspace = store
            .inner
            .load_workspace()
            .expect("load")
            .expect("workspace");
        let collab = store.inner.load_collab().expect("load").expect("collab");
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server.enable_async_persistence();
        server
    };
    let request = |key: &str, title: &str| {
        ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": title, "icon": ""}).to_string()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", key)
    };
    let key = "8b7a6c5d-4e3f-4a2b-9c1d-000000000051";
    let fail_after_commit = Arc::new(AtomicUsize::new(1));
    let fail_loads = Arc::new(AtomicUsize::new(0));
    let mut server = open(fail_after_commit.clone(), fail_loads.clone());
    let first: ApiResponse = server.handle(&request(key, "Committed despite lost ack"));
    assert!(
        (200..300).contains(&first.status),
        "a durable commit whose acknowledgement was lost must be confirmed, not blocked: {}",
        first.body
    );
    let first_page_id =
        serde_json::from_str::<serde_json::Value>(&first.body).unwrap()["data"]["id"]
            .as_str()
            .expect("page id")
            .to_string();
    let retry: ApiResponse = server.handle(&request(key, "Committed despite lost ack"));
    assert!(
        (200..300).contains(&retry.status),
        "same-key retry must replay after reconciliation: {}",
        retry.body
    );
    let retry_page_id =
        serde_json::from_str::<serde_json::Value>(&retry.body).unwrap()["data"]["id"]
            .as_str()
            .expect("page id")
            .to_string();
    assert_eq!(retry_page_id, first_page_id);
    let independent: ApiResponse = server.handle(&request(
        "8b7a6c5d-4e3f-4a2b-9c1d-000000000052",
        "Independent after reconciliation",
    ));
    assert!(
        (200..300).contains(&independent.status),
        "independent mutations must work after recovery: {}",
        independent.body
    );
    drop(server);
    let mut restarted = open(Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let replay: ApiResponse = restarted.handle(&request(key, "Committed despite lost ack"));
    assert!(
        (200..300).contains(&replay.status),
        "restart replay must succeed: {}",
        replay.body
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&replay.body).unwrap()["data"]["id"],
        first_page_id
    );
    drop(restarted);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Committed despite lost ack")
            .count(),
        1,
        "exactly one committed page must be durable"
    );
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Independent after reconciliation")
            .count(),
        1
    );

    // A temporary reload outage after the durable commit keeps recovery
    // closed only until the retry can read the authoritative outcome.
    let fail_after_commit = Arc::new(AtomicUsize::new(1));
    let fail_loads = Arc::new(AtomicUsize::new(1));
    let mut server = open(fail_after_commit, fail_loads);
    let key2 = "8b7a6c5d-4e3f-4a2b-9c1d-000000000053";
    let uncertain: ApiResponse = server.handle(&request(key2, "Temporary reload outage"));
    assert_eq!(uncertain.status, 503, "{}", uncertain.body);
    let recovered: ApiResponse = server.handle(&request(key2, "Temporary reload outage"));
    assert!(
        (200..300).contains(&recovered.status),
        "retry after reload availability must reconcile the commit: {}",
        recovered.body
    );
    drop(server);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .pages
            .iter()
            .filter(|page| page.title == "Temporary reload outage")
            .count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn upload_cleanup_never_records_a_creation_outcome_without_the_upload() {
    use ion_of_notes::model::{FileUpload, UploadStatus};
    use ion_of_notes::server::{API_VERSION, ApiResponse};

    let dir = common::temp_dir("upload-cleanup-atomic");
    let db = dir.join("shared.sqlite");
    let mut workspace = Workspace::seed("upload-cleanup-atomic");
    workspace.file_uploads.push(FileUpload {
        object: "file_upload".into(),
        id: "upload-expired".into(),
        created_time: "2000-01-01T00:00:00Z".into(),
        last_edited_time: "2000-01-01T00:00:00Z".into(),
        expiry_time: Some("2000-01-01T01:00:00Z".into()),
        status: UploadStatus::Pending,
        completed: false,
        filename: Some("expired.txt".into()),
        content_type: Some("text/plain".into()),
        content_length: Some(7),
        upload_url: Some("local://file_uploads/upload-expired/send".into()),
        complete_url: None,
        created_by: Some("m-owner".into()),
        page_id: Some("p-home".into()),
    });
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let open = |fail_response_outcomes: Arc<std::sync::atomic::AtomicUsize>| {
        let inner = SqliteStore::open(&db).expect("store");
        let store = CommitThenErrorStore {
            inner,
            fail_after_commit: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            fail_workspace_loads: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            fail_response_outcomes,
            write_gate: Arc::new(Mutex::new(None)),
            write_started: Arc::new(Mutex::new(None)),
            read_gate: Arc::new(Mutex::new(None)),
            read_attempted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let workspace = store
            .inner
            .load_workspace()
            .expect("load")
            .expect("workspace");
        let collab = store.inner.load_collab().expect("load").expect("collab");
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server.enable_async_persistence();
        server
    };
    let key = "8b7a6c5d-4e3f-4a2b-9c1d-000000000061";
    let valid_body = serde_json::json!({
        "filename": "new.txt",
        "content_type": "text/plain",
        "content_length": 3,
        "page_id": "p-home"
    })
    .to_string();
    let request = |body: &str, key: &str| {
        ApiRequest::new(Method::Post, "/api/v2/file_uploads", Some(body.to_string()))
            .with_header("ion-of-notes-version", API_VERSION)
            .with_header("authorization", "Bearer owner-token")
            .with_header("Idempotency-Key", key)
    };
    let fail_response_outcomes = Arc::new(std::sync::atomic::AtomicUsize::new(1));
    let mut server = open(fail_response_outcomes);
    let failed: ApiResponse = server.handle(&request(&valid_body, key));
    assert_eq!(failed.status, 503, "{}", failed.body);
    let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
    let outcomes: i64 = admin
        .query_row(
            "SELECT COUNT(*) FROM cluster_mutations WHERE mutation_id = ?1",
            [key],
            |row| row.get(0),
        )
        .expect("count outcomes");
    assert_eq!(
        outcomes, 0,
        "a failed upload creation must not record an outcome from cleanup"
    );
    let retry: ApiResponse = server.handle(&request(&valid_body, key));
    assert!(
        (200..300).contains(&retry.status),
        "retry must create the upload instead of replaying cleanup: {}",
        retry.body
    );
    let created_id = serde_json::from_str::<serde_json::Value>(&retry.body).unwrap()["data"]["id"]
        .as_str()
        .expect("upload id")
        .to_string();
    drop(server);
    let mut restarted = open(Arc::new(std::sync::atomic::AtomicUsize::new(0)));
    let replay: ApiResponse = restarted.handle(&request(&valid_body, key));
    assert!(
        (200..300).contains(&replay.status),
        "restart replay must succeed: {}",
        replay.body
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&replay.body).unwrap()["data"]["id"],
        created_id
    );
    drop(restarted);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert!(
        persisted
            .file_uploads
            .iter()
            .all(|upload| upload.id != "upload-expired")
    );
    assert_eq!(
        persisted
            .file_uploads
            .iter()
            .filter(|upload| upload.id == created_id)
            .count(),
        1
    );

    // A validation error after cleanup must also leave no committed outcome.
    let mut server = open(Arc::new(std::sync::atomic::AtomicUsize::new(0)));
    let invalid_key = "8b7a6c5d-4e3f-4a2b-9c1d-000000000062";
    let invalid: ApiResponse = server.handle(&request("{not json", invalid_key));
    assert_eq!(invalid.status, 400, "{}", invalid.body);
    let retry: ApiResponse = server.handle(&request(&valid_body, invalid_key));
    assert!(
        (200..300).contains(&retry.status),
        "valid retry after a validation error must not replay cleanup: {}",
        retry.body
    );
    drop(server);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted
            .file_uploads
            .iter()
            .filter(|upload| upload.status == UploadStatus::Pending)
            .count(),
        2
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn delayed_async_commit_after_timeout_recovers_without_losing_confirmed_data() {
    use ion_of_notes::server::{API_VERSION, ApiResponse};
    use std::sync::mpsc::channel;

    let dir = common::temp_dir("async-delayed-commit-recovery");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("async-delayed-commit-recovery");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let (release, gate) = channel();
    let (started, write_started) = channel();
    let inner = SqliteStore::open(&db).expect("store");
    let store = CommitThenErrorStore {
        inner,
        fail_after_commit: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        fail_workspace_loads: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        fail_response_outcomes: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        write_gate: Arc::new(Mutex::new(Some(gate))),
        write_started: Arc::new(Mutex::new(Some(started))),
        read_gate: Arc::new(Mutex::new(None)),
        read_attempted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    let workspace = store
        .inner
        .load_workspace()
        .expect("load")
        .expect("workspace");
    let collab = store.inner.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    server.enable_async_persistence();
    server.configure_persistence_flush_timeout(std::time::Duration::from_millis(50));
    let request = |key: &str, title: &str| {
        ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": title, "icon": ""}).to_string()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", key)
    };
    let key = "8b7a6c5d-4e3f-4a2b-9c1d-000000000071";
    let first: ApiResponse = server.handle(&request(key, "Delayed committed page"));
    assert_eq!(first.status, 503, "{}", first.body);
    write_started
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("worker reached the gated write");
    release.send(()).unwrap();
    let retry: ApiResponse = server.handle(&request(key, "Delayed committed page"));
    assert!(
        (200..300).contains(&retry.status),
        "retry must reconcile the late commit and install the durable page: {}",
        retry.body
    );
    assert!(
        server
            .workspace
            .pages
            .iter()
            .any(|page| page.title == "Delayed committed page"),
        "the confirmed page must be installed in memory after recovery"
    );
    let independent: ApiResponse = server.handle(&request(
        "8b7a6c5d-4e3f-4a2b-9c1d-000000000072",
        "Independent after late commit",
    ));
    assert!(
        (200..300).contains(&independent.status),
        "independent mutation must succeed: {}",
        independent.body
    );
    let upload_request = ApiRequest::new(
        Method::Post,
        "/api/v2/file_uploads",
        Some(
            serde_json::json!({
                "filename": "kept.txt",
                "content_type": "text/plain",
                "content_length": 4,
                "page_id": "p-home"
            })
            .to_string(),
        ),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", "8b7a6c5d-4e3f-4a2b-9c1d-000000000073");
    let upload_response: ApiResponse = server.handle(&upload_request);
    assert!(
        (200..300).contains(&upload_response.status),
        "upload creation must succeed after recovery: {}",
        upload_response.body
    );
    server.persist().expect("full snapshot after recovery");
    drop(server);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert!(
        persisted
            .pages
            .iter()
            .any(|page| page.title == "Delayed committed page"),
        "full persistence after recovery must not remove the confirmed page"
    );
    assert!(
        persisted
            .pages
            .iter()
            .any(|page| page.title == "Independent after late commit")
    );
    assert!(
        persisted
            .file_uploads
            .iter()
            .any(|upload| upload.filename.as_deref() == Some("kept.txt"))
    );
    let inner = SqliteStore::open(&db).expect("restart store");
    let workspace = inner.load_workspace().expect("load").expect("workspace");
    let collab = inner.load_collab().expect("load").expect("collab");
    let mut restarted =
        WorkspaceServer::with_stores(workspace, collab, inner.clone(), inner.clone());
    restarted.use_snapshot_store(inner);
    let replay: ApiResponse = restarted.handle(&request(key, "Delayed committed page"));
    assert!(
        (200..300).contains(&replay.status),
        "restart replay must succeed: {}",
        replay.body
    );
    assert!(
        restarted
            .workspace
            .pages
            .iter()
            .any(|page| page.title == "Delayed committed page")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn outcome_unknown_blocks_direct_full_writes_and_keeps_durable_page() {
    use ion_of_notes::server::{API_VERSION, ApiResponse};
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::channel;

    let dir = common::temp_dir("outcome-unknown-direct-write");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("outcome-unknown-direct-write");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let (release, gate) = channel();
    let (started, _write_started) = channel();
    let inner = SqliteStore::open(&db).expect("store");
    let store = CommitThenErrorStore {
        inner,
        fail_after_commit: Arc::new(AtomicUsize::new(0)),
        fail_workspace_loads: Arc::new(AtomicUsize::new(0)),
        fail_response_outcomes: Arc::new(AtomicUsize::new(0)),
        write_gate: Arc::new(Mutex::new(Some(gate))),
        write_started: Arc::new(Mutex::new(Some(started))),
        read_gate: Arc::new(Mutex::new(None)),
        read_attempted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    let workspace = store
        .inner
        .load_workspace()
        .expect("load")
        .expect("workspace");
    let collab = store.inner.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    server.enable_async_persistence();
    server.configure_persistence_flush_timeout(std::time::Duration::from_millis(50));
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Unknown but durable", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", "8b7a6c5d-4e3f-4a2b-9c1d-000000000081");
    let first: ApiResponse = server.handle(&request);
    assert_eq!(first.status, 503, "{}", first.body);
    release.send(()).unwrap();
    // Wait for the worker to commit while the server still reports unknown.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let disk = SqliteStore::open(&db)
            .expect("disk")
            .load_workspace()
            .expect("load")
            .expect("workspace");
        if disk
            .pages
            .iter()
            .any(|page| page.title == "Unknown but durable")
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "late write never committed"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(
        server.persistence_health(),
        ion_of_notes::server::PersistenceHealth::OutcomeUnknown
    );
    let full = server.persist().unwrap_err();
    assert_eq!(full.kind(), io::ErrorKind::WouldBlock);
    let collab_error = server.persist_collab().unwrap_err();
    assert_eq!(collab_error.kind(), io::ErrorKind::WouldBlock);
    let disk = SqliteStore::open(&db)
        .expect("disk")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert!(
        disk.pages
            .iter()
            .any(|page| page.title == "Unknown but durable"),
        "blocked full writes must not remove the durable page"
    );
    let retry: ApiResponse = server.handle(&request);
    assert!(
        (200..300).contains(&retry.status),
        "retry after blocking full writes must recover: {}",
        retry.body
    );
    drop(server);
    let disk = SqliteStore::open(&db)
        .expect("disk")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        disk.pages
            .iter()
            .filter(|page| page.title == "Unknown but durable")
            .count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn blocked_diagnostic_reads_do_not_extend_recovery_timeout() {
    use ion_of_notes::server::{API_VERSION, ApiResponse};
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::channel;

    let dir = common::temp_dir("blocked-diagnostic-read");
    let db = dir.join("shared.sqlite");
    let workspace = Workspace::seed("blocked-diagnostic-read");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&workspace, &collab)
        .expect("seed snapshot");
    let (release_write, write_gate) = channel();
    let (started, _write_started) = channel();
    let (release_read, read_gate) = channel();
    let inner = SqliteStore::open(&db).expect("store");
    let store = CommitThenErrorStore {
        inner,
        fail_after_commit: Arc::new(AtomicUsize::new(0)),
        fail_workspace_loads: Arc::new(AtomicUsize::new(0)),
        fail_response_outcomes: Arc::new(AtomicUsize::new(0)),
        write_gate: Arc::new(Mutex::new(Some(write_gate))),
        write_started: Arc::new(Mutex::new(Some(started))),
        read_gate: Arc::new(Mutex::new(Some(read_gate))),
        read_attempted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    let read_attempted = Arc::clone(&store.read_attempted);
    let workspace = store
        .inner
        .load_workspace()
        .expect("load")
        .expect("workspace");
    let collab = store.inner.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    server.enable_async_persistence();
    server.configure_persistence_flush_timeout(std::time::Duration::from_millis(50));
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Blocked read", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", "8b7a6c5d-4e3f-4a2b-9c1d-000000000082");
    let (done, wait) = channel();
    let handle = std::thread::spawn(move || {
        let response: ApiResponse = server.handle(&request);
        let _ = done.send((response, server));
    });
    let (response, mut server) = wait
        .recv_timeout(std::time::Duration::from_secs(1))
        .expect("recovery response must not wait for a diagnostic store read");
    assert_eq!(response.status, 503, "{}", response.body);
    assert!(
        !read_attempted.load(std::sync::atomic::Ordering::SeqCst),
        "barrier timeout must not perform a blocking diagnostic read"
    );
    release_write.send(()).unwrap();
    release_read.send(()).unwrap();
    handle.join().unwrap();
    let retry: ApiResponse = server.handle(
        &ApiRequest::new(
            Method::Post,
            "/api/v2/pages",
            Some(serde_json::json!({"title": "Blocked read", "icon": ""}).to_string()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", "8b7a6c5d-4e3f-4a2b-9c1d-000000000082"),
    );
    assert!(
        (200..300).contains(&retry.status),
        "retry after unblocking must recover: {}",
        retry.body
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(feature = "desktop")]
#[test]
fn desktop_snapshot_requires_current_revision_after_recovery() {
    use ion_of_notes::app::{DesktopApi, desktop_session::DesktopSession};
    use ion_of_notes::server::{API_VERSION, ApiResponse};
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::channel;

    let dir = common::temp_dir("desktop-stale-snapshot");
    let db = dir.join("shared.sqlite");
    let initial = Workspace::seed("desktop-stale-snapshot");
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&initial, &collab)
        .expect("seed snapshot");
    let (release, gate) = channel();
    let (started, _write_started) = channel();
    let inner = SqliteStore::open(&db).expect("store");
    let store = CommitThenErrorStore {
        inner,
        fail_after_commit: Arc::new(AtomicUsize::new(0)),
        fail_workspace_loads: Arc::new(AtomicUsize::new(0)),
        fail_response_outcomes: Arc::new(AtomicUsize::new(0)),
        write_gate: Arc::new(Mutex::new(Some(gate))),
        write_started: Arc::new(Mutex::new(Some(started))),
        read_gate: Arc::new(Mutex::new(None)),
        read_attempted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    let workspace = store
        .inner
        .load_workspace()
        .expect("load")
        .expect("workspace");
    let collab = store.inner.load_collab().expect("load").expect("collab");
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    server.enable_async_persistence();
    server.configure_persistence_flush_timeout(std::time::Duration::from_millis(50));
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let request = ApiRequest::new(
        Method::Post,
        "/api/v2/pages",
        Some(serde_json::json!({"title": "Recovered page", "icon": ""}).to_string()),
    )
    .with_header("ion-of-notes-version", API_VERSION)
    .with_header("authorization", "Bearer owner-token")
    .with_header("Idempotency-Key", "8b7a6c5d-4e3f-4a2b-9c1d-000000000083");
    let first: ApiResponse = client.api_mut().handle(&request);
    assert_eq!(first.status, 503, "{}", first.body);
    release.send(()).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let disk = SqliteStore::open(&db)
            .expect("disk")
            .load_workspace()
            .expect("load")
            .expect("workspace");
        if disk.pages.iter().any(|page| page.title == "Recovered page") {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "late write never committed"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let mut stale = initial.clone();
    stale.name = "Stale rename".into();
    let blocked = DesktopSession::submit_workspace_snapshot(&mut client, stale.clone());
    assert_eq!(
        blocked
            .expect_err("snapshot during OutcomeUnknown must be blocked")
            .kind(),
        io::ErrorKind::WouldBlock
    );
    let retry: ApiResponse = client.api_mut().handle(&request);
    assert!(
        (200..300).contains(&retry.status),
        "retry must recover the page: {}",
        retry.body
    );
    let stale_result = DesktopSession::submit_workspace_snapshot(&mut client, stale);
    assert!(
        stale_result.is_err(),
        "stale snapshot from revision 0 must conflict with recovered revision 1"
    );
    let current = client.workspace_v2().expect("current workspace");
    assert!(
        current
            .pages
            .iter()
            .any(|page| page.title == "Recovered page"),
        "stale snapshot must not remove recovered page"
    );
    let mut updated = current.clone();
    updated.name = "Current rename".into();
    let accepted = DesktopSession::submit_workspace_snapshot(&mut client, updated)
        .expect("snapshot with current source revision is accepted");
    assert_eq!(accepted.version, current.version + 1);
    assert!(
        accepted
            .pages
            .iter()
            .any(|page| page.title == "Recovered page")
    );
    let DesktopApi::Local(server) = client.api_mut() else {
        unreachable!()
    };
    server.flush_persistence().expect("flush accepted snapshot");
    drop(client);
    let disk = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(disk.name, "Current rename");
    assert_eq!(
        disk.pages
            .iter()
            .filter(|page| page.title == "Recovered page")
            .count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn background_flush_reports_failed_writes_until_a_full_snapshot_recovers() {
    let (mut server, store) =
        server_with_snapshot_store(Workspace::seed("failed-worker"), CollabState::new());
    server.enable_async_persistence();
    let mut client = Client::new(server);
    let mut page = client.get_page("p-home").unwrap();
    store.set_fail(true);
    page.title = "Background edit".into();
    page = client.update_page(&page).unwrap();

    let error = client.api().flush_persistence().unwrap_err();
    assert!(error.to_string().contains("injected snapshot failure"));
    assert_eq!(client.api().async_persistence_failures(), 1);

    store.set_fail(false);
    page.title = "Later partial edit".into();
    let _ = client.update_page(&page);
    assert!(client.api().flush_persistence().is_err());

    client.api().persist().unwrap();
    let revision = client.api().flush_persistence().unwrap().unwrap();
    let (saved, _) = store.state();
    assert_eq!(revision.workspace_version, saved.version);
    assert_eq!(saved.page("p-home").unwrap().title, "Later partial edit");
}

#[test]
fn background_flush_times_out_while_storage_is_paused() {
    use std::sync::mpsc::{channel, sync_channel};
    use std::time::Duration;

    let workspace = Workspace::seed("paused");
    let collab = CollabState::new();
    let durable = MemorySnapshotStore::new(workspace.clone(), collab.clone());
    let (release, paused) = sync_channel(0);
    let (started, writes) = channel();
    let store = GatedStore {
        inner: durable.clone(),
        first_write: Mutex::new(Some(paused)),
        started,
    };
    let mut server = WorkspaceServer::with_stores(workspace, collab, store, durable);
    server.enable_async_persistence();
    let mut client = Client::new(server);
    let mut page = client.get_page("p-home").unwrap();
    page.title = "Paused edit".into();
    client.update_page(&page).unwrap();
    let started = writes.recv_timeout(Duration::from_secs(5));
    let flush = client.api().flush_persistence_with_timeout(Duration::ZERO);
    release.send(()).unwrap();

    assert_eq!(started.unwrap(), "Paused edit");
    assert_eq!(flush.unwrap_err().kind(), io::ErrorKind::TimedOut);
    assert!(client.api().flush_persistence().unwrap().is_some());
}

#[test]
fn workspace_transition_keeps_the_old_selection_when_replacement_fails() {
    use ion_of_notes::{app::transition_local_workspace, model::WorkspaceCatalog};

    let workspace = Workspace::seed("Original");
    let (server, store) = server_with_snapshot_store(workspace.clone(), CollabState::new());
    let mut client = Client::new(server);
    let mut catalog = WorkspaceCatalog::new(workspace.clone());
    let mut replacement = Workspace::seed("Replacement");
    replacement.settings.id = "replacement".into();
    let mut proposed = catalog.clone();
    proposed.add(replacement);
    store.set_fail(true);

    assert!(transition_local_workspace(&mut client, &mut catalog, proposed, None).is_err());
    assert_eq!(client.workspace().unwrap(), workspace);
    assert_eq!(catalog.active(), Some(&workspace));
}

#[test]
fn workspace_transition_restores_the_previous_workspace_when_catalog_save_fails() {
    use ion_of_notes::{app::transition_local_workspace, model::WorkspaceCatalog};

    let workspace = Workspace::seed("Original");
    let (server, store) = server_with_snapshot_store(workspace.clone(), CollabState::new());
    let mut client = Client::new(server);
    let mut catalog = WorkspaceCatalog::new(workspace.clone());
    let mut replacement = Workspace::seed("Replacement");
    replacement.settings.id = "replacement".into();
    let mut proposed = catalog.clone();
    proposed.add(replacement);
    let blocked = common::temp_path("catalog-save-blocked", "json");
    std::fs::write(&blocked, b"not a directory").unwrap();
    let path = blocked.join("workspaces.json");

    let result = transition_local_workspace(&mut client, &mut catalog, proposed, Some(&path));
    common::remove(&blocked);
    assert!(result.is_err());
    assert_eq!(catalog.active(), Some(&workspace));
    let restored = client.workspace().unwrap();
    assert_eq!(restored.settings.id, workspace.settings.id);
    assert_eq!(restored.pages, workspace.pages);
    assert_eq!(store.state().0, restored);
}

#[test]
fn interrupted_workspace_transition_preserves_the_latest_departing_workspace() {
    use ion_of_notes::app::{
        DesktopApi, build_desktop_catalog_at_paths, transition_local_workspace,
    };
    use ion_of_notes::server::ApiResponse;
    use std::path::PathBuf;
    use std::process::Command;

    const PROFILE_VAR: &str = "ION_TEST_INTERRUPTED_WORKSPACE_PROFILE";
    const INTERRUPTED: i32 = 47;
    const TEST_NAME: &str =
        "interrupted_workspace_transition_preserves_the_latest_departing_workspace";

    struct ExitAfterInstall<'a>(&'a mut DesktopApi);
    impl RequestTransport for ExitAfterInstall<'_> {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.0.handle(request);
            if request.method == Method::Put
                && request.path == "/api/workspace"
                && response.status == 200
            {
                std::process::exit(INTERRUPTED);
            }
            response
        }
    }

    if let Some(directory) = std::env::var_os(PROFILE_VAR) {
        let directory = PathBuf::from(directory);
        let (mut client, _, mut catalog) = build_desktop_catalog_at_paths(
            directory.join("workspace.json"),
            directory.join("collab.json"),
        )
        .unwrap();
        let mut page = client.get_page("p-home").unwrap();
        page.title = "Latest departing edit".into();
        client.update_page(&page).unwrap();

        let mut target = Workspace::seed("Replacement");
        target.settings.id = "replacement".into();
        let mut proposed = catalog.clone();
        assert!(proposed.add(target));
        let mut client = Client::new(ExitAfterInstall(client.api_mut()));
        drop(transition_local_workspace(
            &mut client,
            &mut catalog,
            proposed,
            Some(&directory.join("workspaces.json")),
        ));
        panic!("child did not reach the interruption point");
    }

    let directory = common::temp_dir("interrupted-workspace-transition");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST_NAME])
        .env(PROFILE_VAR, &directory)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(INTERRUPTED));
    let workspace_path = directory.join("workspace.json");
    assert_eq!(
        ion_of_notes::store::load(&workspace_path)
            .unwrap()
            .settings
            .id,
        "replacement"
    );

    let (_, recovered, catalog) =
        build_desktop_catalog_at_paths(workspace_path, directory.join("collab.json")).unwrap();
    for file in ["workspace.json", "collab.json", "workspaces.json"] {
        common::remove(&directory.join(file));
    }
    std::fs::remove_dir_all(directory).unwrap();
    assert_ne!(recovered.settings.id, "replacement");
    assert_eq!(catalog.active(), Some(&recovered));
    assert_eq!(
        recovered.page("p-home").unwrap().title,
        "Latest departing edit"
    );
}

#[test]
fn workspace_replacements_require_the_current_source_revision() {
    use ion_of_notes::model::Page;
    use ion_of_notes::server::{API_VERSION, Envelope};

    fn data<T: serde::de::DeserializeOwned>(response: ion_of_notes::server::ApiResponse) -> T {
        let envelope: Envelope<T> = serde_json::from_str(&response.body).unwrap();
        envelope.data.unwrap()
    }

    let initial = Workspace::seed("revision-guard");
    let mut server = WorkspaceServer::new(initial.clone());
    let mut page: Page =
        data(server.handle(&ApiRequest::new(Method::Get, "/api/pages/p-home", None)));
    page.title = "Advanced revision".into();
    let patch = server.handle(&ApiRequest::new(
        Method::Patch,
        "/api/pages/p-home",
        Some(serde_json::to_string(&page).unwrap()),
    ));
    assert_eq!(patch.status, 200, "{}", patch.body);
    assert_eq!(server.workspace.version, 1);

    let mut stale = initial.clone();
    stale.name = "Stale replacement".into();
    assert_eq!(stale.version, 0);
    for request in [
        ApiRequest::new(
            Method::Put,
            "/api/workspace",
            Some(serde_json::to_string(&stale).unwrap()),
        ),
        ApiRequest::new(
            Method::Put,
            "/api/v2/workspace",
            Some(serde_json::to_string(&stale).unwrap()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token"),
    ] {
        let response = server.handle(&request);
        assert_eq!(response.status, 400, "{}", response.body);
        assert_eq!(server.workspace.version, 1);
        assert_eq!(server.workspace.name, "revision-guard");
        assert_eq!(
            server.workspace.page("p-home").unwrap().title,
            "Advanced revision"
        );
    }

    let current = server.workspace.clone();
    let mut fresh = current.clone();
    fresh.name = "Current replacement".into();
    let accepted = server.handle(
        &ApiRequest::new(
            Method::Put,
            "/api/v2/workspace",
            Some(serde_json::to_string(&fresh).unwrap()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token"),
    );
    assert_eq!(accepted.status, 200, "{}", accepted.body);
    let envelope: Envelope<Workspace> = serde_json::from_str(&accepted.body).unwrap();
    let accepted = envelope.data.unwrap();
    assert_eq!(accepted.version, 2);
    assert_eq!(accepted.name, "Current replacement");
    assert_eq!(accepted.page("p-home").unwrap().title, "Advanced revision");
}

#[cfg(feature = "desktop")]
#[test]
fn snapshot_submission_validates_coherence_and_operation_identity() {
    use ion_of_notes::app::{DesktopApi, desktop_session::DesktopSession};
    use ion_of_notes::server::WorkspaceSnapshotSubmission;

    let initial = Workspace::seed("snapshot-operation");
    let mut server = WorkspaceServer::new(initial.clone());
    server.enable_async_persistence();
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let mut workspace = initial.clone();
    workspace.name = "Applied once".into();
    let submission = WorkspaceSnapshotSubmission {
        workspace_id: workspace.settings.id.clone(),
        expected_revision: 0,
        operation_id: "snapshot-operation-1".into(),
        workspace: workspace.clone(),
    };
    let accepted =
        DesktopSession::submit_workspace_snapshot_submission(&mut client, submission.clone())
            .expect("current coherent snapshot");
    assert_eq!(accepted.version, 1);
    assert_eq!(accepted.name, "Applied once");

    let replay =
        DesktopSession::submit_workspace_snapshot_submission(&mut client, submission.clone())
            .expect("same operation identity replays without another write");
    assert_eq!(
        replay.version, 1,
        "replay must not bump the workspace revision"
    );
    assert_eq!(replay.name, "Applied once");

    let mut contradictory = submission.clone();
    contradictory.operation_id = "snapshot-operation-2".into();
    contradictory.expected_revision = 1;
    contradictory.workspace.version = 0;
    let error = DesktopSession::submit_workspace_snapshot_submission(&mut client, contradictory)
        .expect_err("contradictory expected/workspace revisions must be rejected");
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(client.workspace().unwrap().version, 1);

    let mut mismatch = submission.clone();
    mismatch.operation_id = "snapshot-operation-1".into();
    mismatch.workspace.name = "Conflicting reuse".into();
    let error = DesktopSession::submit_workspace_snapshot_submission(&mut client, mismatch)
        .expect_err("operation id reuse with different content must be rejected");
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    let current = client.workspace().unwrap();
    assert_eq!(current.version, 1);
    assert_eq!(current.name, "Applied once");

    let mut empty = submission.clone();
    empty.operation_id = "  ".into();
    let error = DesktopSession::submit_workspace_snapshot_submission(&mut client, empty)
        .expect_err("empty operation id must be rejected");
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);

    let mut stale = initial.clone();
    stale.name = "Stale".into();
    let error = DesktopSession::submit_workspace_snapshot_submission(
        &mut client,
        WorkspaceSnapshotSubmission {
            workspace_id: stale.settings.id.clone(),
            expected_revision: 0,
            operation_id: "snapshot-operation-3".into(),
            workspace: stale,
        },
    )
    .expect_err("stale revision must still be rejected");
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(client.workspace().unwrap().name, "Applied once");
}

#[test]
fn workspace_replacement_requires_matching_content_revision() {
    use ion_of_notes::model::Page;
    use ion_of_notes::server::{API_VERSION, ApiResponse, Envelope};

    fn data<T: serde::de::DeserializeOwned>(response: ApiResponse) -> T {
        let envelope: Envelope<T> = serde_json::from_str(&response.body).unwrap();
        envelope.data.unwrap()
    }
    fn v2(method: Method, path: &str, body: Option<String>) -> ApiRequest {
        ApiRequest::new(method, path, body)
            .with_header("ion-of-notes-version", API_VERSION)
            .with_header("authorization", "Bearer owner-token")
    }

    let initial = Workspace::seed("content-revision");
    let mut server = WorkspaceServer::new(initial.clone());
    let initial: Workspace = data(server.handle(&v2(Method::Get, "/api/v2/workspace", None)));
    let mut local_page: Page = initial.page("p-home").unwrap().clone();
    local_page.title = "Local edit".into();
    assert_eq!(
        server
            .handle(&v2(
                Method::Patch,
                "/api/pages/p-home",
                Some(serde_json::to_string(&local_page).unwrap()),
            ))
            .status,
        200
    );
    let mut peer_page: Page = initial.page("p-start").unwrap().clone();
    peer_page.title = "Peer edit".into();
    assert_eq!(
        server
            .handle(&v2(
                Method::Patch,
                "/api/pages/p-start",
                Some(serde_json::to_string(&peer_page).unwrap()),
            ))
            .status,
        200
    );

    let mut stale = initial.clone();
    stale.page_mut("p-home").unwrap().title = "Local edit".into();
    stale.version = server.workspace.version;
    assert!(
        stale.revision_digest.is_empty(),
        "the stale copy was loaded before the server writes"
    );
    let rejected = server.handle(&v2(
        Method::Put,
        "/api/v2/workspace",
        Some(serde_json::to_string(&stale).unwrap()),
    ));
    assert_eq!(rejected.status, 400, "{}", rejected.body);
    assert_eq!(server.workspace.page("p-start").unwrap().title, "Peer edit");
    assert_eq!(server.workspace.page("p-home").unwrap().title, "Local edit");

    let mut current: Workspace = data(server.handle(&v2(Method::Get, "/api/v2/workspace", None)));
    current.name = "Accepted merge base".into();
    let accepted = server.handle(&v2(
        Method::Put,
        "/api/v2/workspace",
        Some(serde_json::to_string(&current).unwrap()),
    ));
    assert_eq!(accepted.status, 200, "{}", accepted.body);
    let accepted: Workspace = data(accepted);
    assert_eq!(accepted.name, "Accepted merge base");
    assert_eq!(accepted.page("p-start").unwrap().title, "Peer edit");
    assert_eq!(accepted.page("p-home").unwrap().title, "Local edit");
    assert_eq!(accepted.version, current.version + 1);
}

#[test]
fn confirmation_reconciliation_preserves_peer_and_local_changes() {
    use ion_of_notes::model::{Page, reconcile_workspace_confirmation};

    let mut base = Workspace::seed("reconcile");
    base.bump_version();
    let mut local = base.clone();
    local.page_mut("p-home").unwrap().title = "Local pending".into();
    let mut confirmed = base.clone();
    confirmed.page_mut("p-start").unwrap().title = "Peer persisted".into();
    confirmed.bump_version();
    let merged = reconcile_workspace_confirmation(&base, &local, &confirmed);
    assert_eq!(merged.version, confirmed.version);
    assert_eq!(merged.revision_digest, confirmed.revision_digest);
    assert_eq!(merged.page("p-start").unwrap().title, "Peer persisted");
    assert_eq!(merged.page("p-home").unwrap().title, "Local pending");
    let mut added = local.clone();
    added
        .add_page(Page::new("local-new", "Local new page", ""))
        .unwrap();
    let merged_added = reconcile_workspace_confirmation(&base, &added, &confirmed);
    assert!(merged_added.page("local-new").is_some());
    assert_eq!(
        merged_added.page("p-start").unwrap().title,
        "Peer persisted"
    );
}

#[cfg(feature = "desktop")]
#[test]
fn snapshot_submission_persists_effect_and_outcome_atomically() {
    use ion_of_notes::app::{DesktopApi, desktop_session::DesktopSession};
    use ion_of_notes::server::WorkspaceSnapshotSubmission;

    for (case, trigger) in [
        (
            "snapshot-write-failure",
            "CREATE TRIGGER fail_snapshot BEFORE UPDATE ON workspace_meta
             BEGIN SELECT RAISE(ABORT, 'snapshot write failed'); END;",
        ),
        (
            "snapshot-outcome-failure",
            "CREATE TRIGGER fail_snapshot_outcome BEFORE INSERT ON cluster_mutations
             BEGIN SELECT RAISE(ABORT, 'outcome failed'); END;",
        ),
    ] {
        let dir = common::temp_dir(case);
        let db = dir.join("shared.sqlite");
        let initial = Workspace::seed(case);
        let collab = CollabState::new();
        SqliteStore::open(&db)
            .expect("seed store")
            .persist_snapshots(&initial, &collab)
            .expect("seed snapshot");
        let open = || {
            let store = SqliteStore::open(&db).expect("store");
            let workspace = store.load_workspace().unwrap().unwrap();
            let collab = store.load_collab().unwrap().unwrap();
            let mut server =
                WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
            server.use_snapshot_store(store);
            server.enable_async_persistence();
            server
        };
        let mut workspace = initial.clone();
        workspace.name = "Atomic changed".into();
        let submission = WorkspaceSnapshotSubmission {
            workspace_id: workspace.settings.id.clone(),
            expected_revision: workspace.version,
            operation_id: format!("{case}-operation"),
            workspace,
        };
        let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
        admin.execute_batch(trigger).expect("install failure");
        let mut client = Client::new(DesktopApi::Local(Box::new(open())));
        let accepted =
            DesktopSession::submit_workspace_snapshot_submission(&mut client, submission.clone())
                .expect("accepted into async writer");
        assert_eq!(accepted.version, 1);
        let DesktopApi::Local(server) = client.api_mut() else {
            unreachable!()
        };
        assert!(
            server.flush_persistence().is_err(),
            "injected failure must be observable"
        );
        drop(client);

        let persisted = SqliteStore::open(&db)
            .expect("reopen")
            .load_workspace()
            .expect("load")
            .expect("workspace");
        assert_eq!(
            persisted.name, case,
            "failed snapshot transaction must not persist the effect"
        );
        admin
            .execute_batch(
                "DROP TRIGGER IF EXISTS fail_snapshot;
                 DROP TRIGGER IF EXISTS fail_snapshot_outcome;",
            )
            .expect("drop failure trigger");

        let mut client = Client::new(DesktopApi::Local(Box::new(open())));
        let accepted =
            DesktopSession::submit_workspace_snapshot_submission(&mut client, submission)
                .expect("retry after failure clears");
        assert_eq!(accepted.name, "Atomic changed");
        let DesktopApi::Local(server) = client.api_mut() else {
            unreachable!()
        };
        server.flush_persistence().expect("flush retry");
        drop(client);
        let persisted = SqliteStore::open(&db)
            .expect("reopen")
            .load_workspace()
            .expect("load")
            .expect("workspace");
        assert_eq!(persisted.name, "Atomic changed");
        assert_eq!(persisted.version, 1);

        let mut replay = Client::new(DesktopApi::Local(Box::new(open())));
        let replay_result = DesktopSession::submit_workspace_snapshot_submission(
            &mut replay,
            WorkspaceSnapshotSubmission {
                workspace_id: initial.settings.id.clone(),
                expected_revision: 0,
                operation_id: format!("{case}-operation"),
                workspace: {
                    let mut value = initial.clone();
                    value.name = "Atomic changed".into();
                    value
                },
            },
        )
        .expect("durable outcome replays after restart");
        assert_eq!(replay_result.version, 1);
        assert_eq!(replay_result.name, "Atomic changed");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn rejected_reorder_preserves_complete_workspace_after_write_and_restart() {
    use ion_of_notes::client::Client;
    use ion_of_notes::model::Comment;
    use ion_of_notes::server::WorkspaceServer;

    let dir = common::temp_dir("reorder-rejected-atomic");
    let db = dir.join("shared.sqlite");
    let mut initial = Workspace::seed("reorder atomic");
    for page in &mut initial.pages {
        let title = page.title.clone();
        page.blocks[0] = ion_of_notes::model::Block::new(
            format!("{title}-block"),
            ion_of_notes::model::BlockKind::Paragraph,
            format!("{title} block"),
        );
    }
    initial.pages[0].comments.push(Comment::new(
        "preserved-comment",
        "Author",
        "Keep me",
        "now",
    ));
    initial.ensure_data_sources();
    initial.ensure_views();
    initial.sync_revision_digest();
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&initial, &collab)
        .expect("seed");
    let open = || {
        let store = SqliteStore::open(&db).expect("store");
        let workspace = store.load_workspace().unwrap().unwrap();
        let collab = store.load_collab().unwrap().unwrap();
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        Client::new(server)
    };
    let mut client = open();
    let before = client.workspace().expect("workspace");
    let ids: Vec<String> = before.pages.iter().map(|page| page.id.clone()).collect();
    assert_eq!(ids.len(), 5);
    for invalid in [
        vec![
            ids[0].clone(),
            ids[0].clone(),
            ids[2].clone(),
            ids[3].clone(),
            ids[4].clone(),
        ],
        vec![
            ids[0].clone(),
            ids[1].clone(),
            "missing".into(),
            ids[3].clone(),
            ids[4].clone(),
        ],
        ids[..4].to_vec(),
        vec![
            ids[0].clone(),
            ids[1].clone(),
            ids[2].clone(),
            ids[3].clone(),
            ids[4].clone(),
            "extra".into(),
        ],
    ] {
        assert!(client.reorder_pages_v2(&invalid).is_err());
        let after = client.workspace().expect("workspace after rejection");
        assert_eq!(after.pages.len(), 5);
        assert_eq!(after.pages, before.pages);
        assert_eq!(after.comments, before.comments);
        assert_eq!(after.version, before.version);
        assert_eq!(after.revision_digest, before.revision_digest);
        assert_eq!(after.compute_revision_digest(), after.revision_digest);
    }
    let mut renamed = client.workspace().expect("workspace");
    renamed.name = "after rejected reorder".into();
    client
        .replace_workspace_v2(&renamed)
        .expect("legitimate later write");
    drop(client);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(persisted.name, "after rejected reorder");
    assert_eq!(persisted.pages.len(), 5);
    assert_eq!(
        persisted
            .pages
            .iter()
            .map(|page| page.id.clone())
            .collect::<Vec<_>>(),
        ids
    );
    assert_eq!(persisted.pages[0].blocks[0].text, "Home block");
    assert!(
        persisted.pages[0]
            .comments
            .iter()
            .any(|comment| comment.id == "preserved-comment")
    );
    assert_eq!(
        persisted.compute_revision_digest(),
        persisted.revision_digest
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(feature = "desktop")]
#[test]
fn rejected_snapshot_recovers_on_same_instance_before_retry_or_full_write() {
    use ion_of_notes::app::{DesktopApi, desktop_session::DesktopSession};
    use ion_of_notes::server::WorkspaceSnapshotSubmission;

    for after_failure_action in ["persist", "retry"] {
        let case = format!("snapshot-same-instance-{after_failure_action}");
        let dir = common::temp_dir(&case);
        let db = dir.join("shared.sqlite");
        let mut initial = Workspace::seed(&case);
        initial.ensure_data_sources();
        initial.ensure_views();
        initial.sync_revision_digest();
        let collab = CollabState::new();
        SqliteStore::open(&db)
            .expect("seed store")
            .persist_snapshots(&initial, &collab)
            .expect("seed");
        let store = SqliteStore::open(&db).expect("store");
        let workspace = store.load_workspace().unwrap().unwrap();
        let collab = store.load_collab().unwrap().unwrap();
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server.enable_async_persistence();
        let mut client = Client::new(DesktopApi::Local(Box::new(server)));
        let admin = rusqlite::Connection::open(&db).expect("admin sqlite");
        admin
            .execute_batch(
                "CREATE TRIGGER fail_snapshot BEFORE UPDATE ON workspace_meta
                 BEGIN SELECT RAISE(ABORT, 'snapshot write failed'); END;",
            )
            .expect("install failure");
        let mut changed = initial.clone();
        changed.name = "Atomic changed".into();
        let submission = WorkspaceSnapshotSubmission {
            workspace_id: changed.settings.id.clone(),
            expected_revision: 0,
            operation_id: format!("{case}-operation"),
            workspace: changed,
        };
        let accepted =
            DesktopSession::submit_workspace_snapshot_submission(&mut client, submission.clone())
                .expect("accepted into async writer");
        assert_eq!(accepted.version, 1);
        {
            let DesktopApi::Local(server) = client.api_mut() else {
                unreachable!()
            };
            assert!(server.flush_persistence().is_err());
        }
        admin
            .execute_batch("DROP TRIGGER fail_snapshot;")
            .expect("drop trigger");
        if after_failure_action == "persist" {
            let DesktopApi::Local(server) = client.api_mut() else {
                unreachable!()
            };
            assert!(
                server.persist().is_err(),
                "full persist must fail closed while the rejected snapshot baseline is unrecovered"
            );
            let disk = SqliteStore::open(&db)
                .expect("reopen")
                .load_workspace()
                .unwrap()
                .unwrap();
            assert_eq!(disk.name, case);
            assert_eq!(disk.version, 0);
        }
        let retry = DesktopSession::submit_workspace_snapshot_submission(&mut client, submission)
            .expect("same-instance retry recovers the baseline and applies once");
        assert_eq!(retry.name, "Atomic changed");
        assert_eq!(retry.version, 1);
        {
            let DesktopApi::Local(server) = client.api_mut() else {
                unreachable!()
            };
            let durable = server.flush_persistence().expect("flush retry").unwrap();
            assert_eq!(durable.workspace_version, 1);
        }
        drop(client);
        let persisted = SqliteStore::open(&db)
            .expect("reopen")
            .load_workspace()
            .unwrap()
            .unwrap();
        assert_eq!(persisted.name, "Atomic changed");
        assert_eq!(persisted.version, 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(feature = "desktop")]
#[test]
fn only_one_structural_snapshot_may_wait_for_durable_confirmation() {
    use ion_of_notes::app::{DesktopApi, desktop_session::DesktopSession};
    use ion_of_notes::server::WorkspaceSnapshotSubmission;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::{Receiver, Sender, channel};

    #[derive(Clone)]
    struct GatedSnapshotStore {
        inner: SqliteStore,
        fail_next: Arc<AtomicUsize>,
        gate: Arc<Mutex<Option<Receiver<()>>>>,
        started: Arc<Mutex<Option<Sender<()>>>>,
    }

    impl WorkspaceStore for GatedSnapshotStore {
        fn persist(&self, workspace: &Workspace) -> io::Result<()> {
            WorkspaceStore::persist(&self.inner, workspace)
        }

        fn load(&self) -> io::Result<Option<Workspace>> {
            WorkspaceStore::load(&self.inner)
        }
    }

    impl CollabStore for GatedSnapshotStore {
        fn persist(&self, collab: &CollabState) -> io::Result<()> {
            CollabStore::persist(&self.inner, collab)
        }

        fn load(&self) -> io::Result<Option<CollabState>> {
            CollabStore::load(&self.inner)
        }
    }

    impl SnapshotStore for GatedSnapshotStore {
        fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
            self.inner.persist_snapshots(workspace, collab)
        }

        fn persist_with_outcome(
            &self,
            workspace: &Workspace,
            collab: &CollabState,
            page_id: Option<&str>,
            block_id: Option<&str>,
            outcome: Option<&ion_of_notes::cluster::ClusterMutationOutcome>,
        ) -> io::Result<()> {
            if let Some(gate) = self.gate.lock().expect("gate").take() {
                if let Some(started) = self.started.lock().expect("started").take() {
                    let _ = started.send(());
                }
                let _ = gate.recv();
                if self.fail_next.load(std::sync::atomic::Ordering::SeqCst) > 0 {
                    self.fail_next
                        .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    return Err(io::Error::other("injected snapshot outcome failure"));
                }
            }
            self.inner
                .persist_with_outcome(workspace, collab, page_id, block_id, outcome)
        }

        fn load_mutation_outcome(
            &self,
            workspace_id: &str,
            member_id: &str,
            mutation_id: &str,
        ) -> io::Result<Option<ion_of_notes::cluster::ClusterMutationOutcome>> {
            self.inner
                .load_mutation_outcome(workspace_id, member_id, mutation_id)
        }

        fn store_mutation_outcome(
            &self,
            workspace_id: &str,
            outcome: &ion_of_notes::cluster::ClusterMutationOutcome,
        ) -> io::Result<()> {
            self.inner.store_mutation_outcome(workspace_id, outcome)
        }
    }

    let dir = common::temp_dir("snapshot-single-pending");
    let db = dir.join("shared.sqlite");
    let mut initial = Workspace::seed("queued snapshot guard");
    initial.ensure_data_sources();
    initial.ensure_views();
    initial.sync_revision_digest();
    let collab = CollabState::new();
    SqliteStore::open(&db)
        .expect("seed store")
        .persist_snapshots(&initial, &collab)
        .expect("seed");
    let (release, gate) = channel();
    let (started, started_rx) = channel();
    let inner = SqliteStore::open(&db).expect("store");
    let store = GatedSnapshotStore {
        inner: inner.clone(),
        fail_next: Arc::new(AtomicUsize::new(1)),
        gate: Arc::new(Mutex::new(Some(gate))),
        started: Arc::new(Mutex::new(Some(started))),
    };
    let loaded = inner.load_workspace().unwrap().unwrap();
    let loaded_collab = inner.load_collab().unwrap().unwrap();
    let mut server =
        WorkspaceServer::with_stores(loaded, loaded_collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    server.enable_async_persistence();
    let mut client = Client::new(DesktopApi::Local(Box::new(server)));
    let mut first = initial.clone();
    first.name = "should rollback".into();
    let first_submission = WorkspaceSnapshotSubmission {
        workspace_id: initial.settings.id.clone(),
        expected_revision: 0,
        operation_id: "snapshot-guard-first".into(),
        workspace: first.clone(),
    };
    let accepted_first =
        DesktopSession::submit_workspace_snapshot_submission(&mut client, first_submission.clone())
            .expect("first snapshot accepted");
    started_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("first snapshot reached worker");
    let _ = accepted_first;
    let mut second = client.workspace_v2().expect("current accepted workspace");
    second.page_mut("p-home").unwrap().title = "Second snapshot title".into();
    let second_submission = WorkspaceSnapshotSubmission {
        workspace_id: initial.settings.id.clone(),
        expected_revision: second.version,
        operation_id: "snapshot-guard-second".into(),
        workspace: second,
    };
    let second_result =
        DesktopSession::submit_workspace_snapshot_submission(&mut client, second_submission);
    release.send(()).unwrap();
    assert!(
        matches!(
            &second_result,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock
        ),
        "second queued snapshot must be rejected while the first has no durable result: {:?}",
        second_result.err()
    );
    {
        let DesktopApi::Local(server) = client.api_mut() else {
            unreachable!()
        };
        assert!(server.flush_persistence().is_err());
    }
    let disk = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .unwrap()
        .unwrap();
    assert_eq!(disk.name, initial.name);
    assert_eq!(disk.version, 0);
    assert_eq!(
        disk.page("p-home").unwrap().title,
        initial.page("p-home").unwrap().title
    );
    // The same instance recovers its baseline and can persist the first snapshot after failure clears.
    let retry = DesktopSession::submit_workspace_snapshot_submission(&mut client, first_submission)
        .expect("retry recovers baseline and accepts snapshot");
    assert_eq!(retry.name, "should rollback");
    {
        let DesktopApi::Local(server) = client.api_mut() else {
            unreachable!()
        };
        server.flush_persistence().expect("retry flush");
    }
    drop(client);
    let persisted = SqliteStore::open(&db)
        .expect("reopen")
        .load_workspace()
        .unwrap()
        .unwrap();
    assert_eq!(persisted.name, "should rollback");
    assert_eq!(persisted.version, 1);
    assert_eq!(
        persisted.page("p-home").unwrap().title,
        initial.page("p-home").unwrap().title
    );
    assert_eq!(
        persisted.compute_revision_digest(),
        persisted.revision_digest
    );
    let _ = std::fs::remove_dir_all(dir);
}
