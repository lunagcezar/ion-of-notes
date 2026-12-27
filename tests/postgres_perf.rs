//! Opt-in PostgreSQL write/read amplification benchmark matrix (spec 495).
//!
//! Run against a disposable PostgreSQL database:
//!
//! ```text
//! ION_OF_NOTES_POSTGRES_PERF=1 \
//! ION_OF_NOTES_POSTGRES_TEST_URL=postgres://... \
//! cargo test --locked --release --no-default-features --features postgres \
//!   --test postgres_perf -- --nocapture --test-threads=1
//! ```
//!
//! Optional `ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=small,typical` filters the
//! matrix while keeping every scenario available in the harness. The test
//! asserts correctness; printed latency, allocated bytes, WAL bytes, heap
//! blocks, scanned rows and modified-row counts are the measurements.

#![cfg(feature = "postgres")]

mod common;

use ion_of_notes::auth::NoAuthStore;
use ion_of_notes::cluster::{
    ClusterMutationOutcome, ClusterPublication, ClusterWiring, ClusterWriteContext,
    ClusterWriteScope,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
use ion_of_notes::server::{ApiRequest, Method, OWNER_TOKEN, RequestTransport, WorkspaceServer};
use ion_of_notes::store::{
    ClusterCrdtChanges, ClusterDocumentStore, ClusterProjectionSnapshot, ClusterRevisions,
    ClusterSnapshot, CollabStore, PostgresStore, SnapshotStore, WorkspaceStore,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

const TRUNCATE: &str = "TRUNCATE workspace_meta, workspace_pages, workspace_blocks, collab, \
collab_versions, accounts, sessions, email_tokens, email_verified, cluster_publications, \
cluster_mutations, cluster_crdt_documents, cluster_workspace_leases, cluster_worker_leases, \
cluster_event_sequences, cluster_events, cluster_event_publications, cluster_content_objects";

struct MeasuredAllocator;

static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);
static ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

impl MeasuredAllocator {
    fn allocated(bytes: usize) {
        LIVE_BYTES.fetch_add(bytes, Ordering::Relaxed);
        ALLOCATED_BYTES.fetch_add(bytes, Ordering::Relaxed);
    }
}

// SAFETY: Every operation forwards the identical pointer and layout to
// System; counters only observe successful allocations/releases.
unsafe impl GlobalAlloc for MeasuredAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            Self::allocated(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            Self::allocated(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let result = unsafe { System.realloc(ptr, layout, size) };
        if !result.is_null() {
            LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
            Self::allocated(size);
        }
        result
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct TableStats {
    inserts: i64,
    updates: i64,
    deletes: i64,
    seq_scans: i64,
    idx_scans: i64,
    heap_blocks: i64,
}

impl TableStats {
    fn delta(self, before: Self) -> Self {
        Self {
            inserts: self.inserts - before.inserts,
            updates: self.updates - before.updates,
            deletes: self.deletes - before.deletes,
            seq_scans: self.seq_scans - before.seq_scans,
            idx_scans: self.idx_scans - before.idx_scans,
            heap_blocks: self.heap_blocks - before.heap_blocks,
        }
    }
}

fn table_stats(client: &mut postgres::Client) -> TableStats {
    client
        .batch_execute("SELECT pg_stat_force_next_flush()")
        .unwrap();
    let row = client
        .query_one(
            "SELECT
                COALESCE(SUM(s.n_tup_ins), 0)::bigint,
                COALESCE(SUM(s.n_tup_upd), 0)::bigint,
                COALESCE(SUM(s.n_tup_del), 0)::bigint,
                COALESCE(SUM(s.seq_scan), 0)::bigint,
                COALESCE(SUM(s.idx_scan), 0)::bigint,
                COALESCE((
                    SELECT SUM(io.heap_blks_read + io.heap_blks_hit)
                    FROM pg_statio_user_tables io
                ), 0)::bigint
             FROM pg_stat_user_tables s",
            &[],
        )
        .unwrap();
    TableStats {
        inserts: row.get(0),
        updates: row.get(1),
        deletes: row.get(2),
        seq_scans: row.get(3),
        idx_scans: row.get(4),
        heap_blocks: row.get(5),
    }
}

fn current_lsn(client: &mut postgres::Client) -> String {
    client
        .query_one("SELECT pg_current_wal_lsn()::text", &[])
        .unwrap()
        .get(0)
}

fn wal_bytes_since(client: &mut postgres::Client, lsn: &str) -> i64 {
    client
        .query_one(
            "SELECT pg_wal_lsn_diff(pg_current_wal_lsn(), $1::text::pg_lsn)::bigint",
            &[&lsn],
        )
        .unwrap()
        .get(0)
}

fn database_size(client: &mut postgres::Client) -> i64 {
    client
        .query_one("SELECT pg_database_size(current_database())::bigint", &[])
        .unwrap()
        .get(0)
}

fn workspace_fixture(pages: usize, blocks_per_page: usize) -> Workspace {
    let mut workspace = Workspace::new("PostgreSQL amplification matrix");
    workspace.pages = (0..pages)
        .map(|page| {
            let id = format!("page-{page}");
            let mut model = Page::new(&id, format!("Page {page}"), "");
            model.blocks = (0..blocks_per_page)
                .map(|block| {
                    Block::new(
                        format!("{id}-b{block}"),
                        if block == 0 {
                            BlockKind::Heading1
                        } else {
                            BlockKind::Paragraph
                        },
                        format!("page {page} block {block} searchable token{block}"),
                    )
                })
                .collect();
            model
        })
        .collect();
    workspace.blocks_changed();
    workspace
}

fn collab_fixture(workspace: &Workspace, heavy: bool) -> CollabState {
    let mut collab = CollabState::new();
    if heavy {
        for page in &workspace.pages {
            for revision in 0..8 {
                let mut version = page.clone();
                version.title = format!("{} history {revision}", page.title);
                collab.record_version(&version, "m-owner");
            }
        }
    }
    collab
}

struct Measurement {
    label: &'static str,
    duration_ms: f64,
    allocated_bytes: usize,
    wal_bytes: i64,
    db_bytes_delta: i64,
    stats: TableStats,
}

fn measure(
    label: &'static str,
    url: &str,
    client: &mut postgres::Client,
    run: impl FnOnce(&PostgresStore) -> std::io::Result<()>,
) -> Measurement {
    // A fresh store per operation ensures the writing connection closes after
    // the measured call, flushing that backend's PostgreSQL statistics before
    // the monitoring connection reads the delta.
    let store = PostgresStore::open(url).unwrap();
    let before_stats = table_stats(client);
    let before_lsn = current_lsn(client);
    let before_size = database_size(client);
    let before_alloc = ALLOCATED_BYTES.load(Ordering::Relaxed);
    let started = Instant::now();
    run(&store).unwrap_or_else(|error| panic!("{label}: {error}"));
    let duration = started.elapsed();
    let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed) - before_alloc;
    drop(store);
    let wal = wal_bytes_since(client, &before_lsn);
    let size_delta = database_size(client) - before_size;
    let after_stats = table_stats(client);
    Measurement {
        label,
        duration_ms: duration.as_secs_f64() * 1000.0,
        allocated_bytes: allocated,
        wal_bytes: wal,
        db_bytes_delta: size_delta,
        stats: after_stats.delta(before_stats),
    }
}

fn run_scenario(url: &str, label: &str, pages: usize, blocks: usize, heavy: bool) {
    drop(PostgresStore::open(url).expect("open schema before benchmark"));
    let mut reset = postgres::Client::connect(url, postgres::NoTls).unwrap();
    reset.batch_execute(TRUNCATE).unwrap();
    reset
        .batch_execute("SET stats_fetch_consistency = 'none'")
        .unwrap();
    let setup_started = Instant::now();
    let workspace = workspace_fixture(pages, blocks / pages.max(1));
    let collab = collab_fixture(&workspace, heavy);
    let setup = PostgresStore::open(url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    drop(setup);
    let setup_ms = setup_started.elapsed().as_secs_f64() * 1000.0;
    let workspace_id = workspace.settings.id.clone();
    reset
        .execute(
            "INSERT INTO cluster_workspace_leases
                (workspace_id, owner, token, expires_at_ms, revision)
             VALUES ($1, 'node-perf', 'perf-token',
                (extract(epoch FROM clock_timestamp()) * 1000)::bigint + 3600000, 0)",
            &[&workspace_id],
        )
        .unwrap();
    let mut context = ClusterWriteContext {
        workspace_id: workspace_id.clone(),
        node_id: "node-perf".into(),
        lease_token: "perf-token".into(),
        expected_workspace_revision: workspace.version,
        expected_collaboration_revision: collab.version,
    };
    let publication = |name: &str| ClusterPublication {
        id: name.into(),
        event: ion_of_notes::cluster::ClusterEvent::AccessChanged {
            node_id: "node-perf".into(),
            reason: name.into(),
        },
    };
    let total_blocks = pages * (blocks / pages.max(1));

    let mut candidate = workspace.clone();
    candidate.bump_version();
    candidate.page_mut("page-0").unwrap().title = "Scoped page title".into();
    let page_write = measure("scoped_page_title", url, &mut reset, |store| {
        store.persist_cluster_documents_fenced_scoped(
            &context,
            &workspace_id,
            Some(&candidate),
            &collab,
            &publication("perf-page"),
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Page("page-0".into()),
        )
    });
    let loaded = PostgresStore::open(url)
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    assert_eq!(loaded.page("page-0").unwrap().title, "Scoped page title");
    context.expected_workspace_revision = candidate.version;

    let mut candidate2 = candidate.clone();
    candidate2.bump_version();
    let block = candidate2
        .page_mut("page-0")
        .unwrap()
        .blocks
        .first_mut()
        .unwrap();
    let block_id = block.id.clone();
    block.text = "Scoped block text".into();
    let block_write = measure("scoped_block_edit", url, &mut reset, |store| {
        store.persist_cluster_documents_fenced_scoped(
            &context,
            &workspace_id,
            Some(&candidate2),
            &collab,
            &publication("perf-block"),
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Block {
                page_id: "page-0".into(),
                block_id: block_id.clone(),
            },
        )
    });
    let loaded = PostgresStore::open(url)
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    let stored_block = loaded
        .page("page-0")
        .unwrap()
        .blocks
        .iter()
        .find(|block| block.id == block_id)
        .unwrap();
    assert_eq!(stored_block.text, "Scoped block text");
    context.expected_workspace_revision = candidate2.version;

    let mut candidate3 = candidate2.clone();
    candidate3.bump_version();
    candidate3.page_mut("page-0").unwrap().title = "Full workspace title".into();
    let full_write = measure("full_workspace_replace", url, &mut reset, |store| {
        store
            .persist_cluster_documents_fenced_scoped_baseline(
                &context,
                &workspace_id,
                Some(&candidate3),
                Some(&candidate2),
                &collab,
                &publication("perf-full"),
                None,
                &ClusterCrdtChanges::default(),
                &ClusterWriteScope::Full,
            )
            .map(|_| ())
    });
    let read = measure("load_cluster_snapshot", url, &mut reset, |store| {
        let snapshot = store.load_cluster_snapshot()?.expect("snapshot");
        assert_eq!(snapshot.workspace.version, candidate3.version);
        assert_eq!(
            snapshot.workspace.page("page-0").unwrap().title,
            "Full workspace title"
        );
        Ok(())
    });

    context.expected_workspace_revision = candidate3.version;
    let mut candidate_struct = candidate3.clone();
    candidate_struct.bump_version();
    let mut added_page = Page::new("page-added", "Structural child", "");
    added_page.parent = Some("page-0".into());
    candidate_struct.add_page(added_page).unwrap();
    candidate_struct
        .page_mut("page-0")
        .unwrap()
        .append_subpage("page-added");
    let changes = candidate3.changes_since(&candidate_struct);
    assert_eq!(
        changes.changed_pages,
        vec!["page-0".to_string(), "page-added".to_string()]
    );
    let structural_write = measure("structural_page_create", url, &mut reset, |store| {
        store.persist_cluster_documents_fenced_scoped(
            &context,
            &workspace_id,
            Some(&candidate_struct),
            &collab,
            &publication("perf-structural"),
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Pages {
                changed: changes.changed_pages.clone(),
                removed: changes.removed_pages.clone(),
            },
        )
    });
    let loaded = PostgresStore::open(url)
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    assert!(loaded.page("page-added").is_some());

    println!(
        "scenario={label} pages={pages} blocks={total_blocks} heavy_history={heavy} fixture_seed={setup_ms:.2} ms"
    );
    for measurement in [page_write, block_write, full_write, read, structural_write] {
        let stats = measurement.stats;
        println!(
            "  {}: {:.2} ms alloc={} B wal={} B db_delta={} B ins={} upd={} del={} seq_scan={} idx_scan={} heap_blocks={}",
            measurement.label,
            measurement.duration_ms,
            measurement.allocated_bytes,
            measurement.wal_bytes,
            measurement.db_bytes_delta,
            stats.inserts,
            stats.updates,
            stats.deletes,
            stats.seq_scans,
            stats.idx_scans,
            stats.heap_blocks,
        );
    }
    reset.batch_execute(TRUNCATE).unwrap();
}

#[test]
fn postgres_write_read_amplification_matrix() {
    if std::env::var("ION_OF_NOTES_POSTGRES_PERF").ok().as_deref() != Some("1") {
        eprintln!(
            "SKIPPED: PostgreSQL amplification benchmark requires ION_OF_NOTES_POSTGRES_PERF=1"
        );
        return;
    }
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let filter: Option<Vec<String>> = std::env::var("ION_OF_NOTES_POSTGRES_PERF_SCENARIOS")
        .ok()
        .map(|value| {
            value
                .split(',')
                .map(|name| name.trim().to_ascii_lowercase())
                .filter(|name| !name.is_empty())
                .collect()
        });
    let scenarios = [
        ("small", 10usize, 100usize, false),
        ("typical", 100, 5_000, false),
        ("large", 1_000, 50_000, false),
        ("very_large", 5_000, 250_000, false),
        ("collab_heavy", 100, 5_000, true),
    ];
    for (label, pages, blocks, heavy) in scenarios {
        if filter
            .as_ref()
            .is_some_and(|selected| !selected.iter().any(|name| name == label))
        {
            continue;
        }
        run_scenario(&url, label, pages, blocks, heavy);
    }
}

#[test]
fn postgres_crdt_encoding_and_hydration_matrix() {
    use ion_of_notes::server::CrdtStore;
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, Transact, Update};

    if std::env::var("ION_OF_NOTES_POSTGRES_PERF").ok().as_deref() != Some("1") {
        eprintln!("SKIPPED: PostgreSQL CRDT benchmark requires ION_OF_NOTES_POSTGRES_PERF=1");
        return;
    }
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let filter: Option<Vec<String>> = std::env::var("ION_OF_NOTES_POSTGRES_PERF_SCENARIOS")
        .ok()
        .map(|value| {
            value
                .split(',')
                .map(|name| name.trim().to_ascii_lowercase())
                .filter(|name| !name.is_empty())
                .collect()
        });
    drop(PostgresStore::open(&url).expect("open schema before benchmark"));
    let scenarios = [
        ("crdt_10_pages", 10usize, 10usize),
        ("crdt_100_pages", 100, 50),
        ("crdt_large_page", 1, 5_000),
    ];
    for (label, pages, blocks_per_page) in scenarios {
        if filter
            .as_ref()
            .is_some_and(|selected| !selected.iter().any(|name| name == label))
        {
            continue;
        }
        let mut reset = postgres::Client::connect(&url, postgres::NoTls).unwrap();
        reset.batch_execute(TRUNCATE).unwrap();
        reset
            .batch_execute("SET stats_fetch_consistency = 'none'")
            .unwrap();
        let workspace = workspace_fixture(pages, blocks_per_page);
        assert_eq!(
            workspace
                .pages
                .iter()
                .map(|page| page.blocks.len())
                .sum::<usize>(),
            pages * blocks_per_page,
            "CRDT matrix fixture must contain exactly pages * blocks_per_page blocks"
        );
        let workspace_id = workspace.settings.id.clone();
        let crdt = CrdtStore::new();
        for page in &workspace.pages {
            crdt.ensure_page(&workspace, &page.id).unwrap();
        }

        let encode_alloc = ALLOCATED_BYTES.load(Ordering::Relaxed);
        let encode_started = Instant::now();
        let mut documents = Vec::with_capacity(pages);
        for page in &workspace.pages {
            let (bytes, _) = crdt.sync(&workspace, &page.id, None).unwrap();
            documents.push((page.id.clone(), bytes));
        }
        let encode_duration = encode_started.elapsed();
        let encoded_alloc = ALLOCATED_BYTES.load(Ordering::Relaxed) - encode_alloc;
        let total_document_bytes: usize = documents.iter().map(|(_, bytes)| bytes.len()).sum();

        let decode_alloc = ALLOCATED_BYTES.load(Ordering::Relaxed);
        let decode_started = Instant::now();
        for (_, bytes) in &documents {
            let update = Update::decode_v1(bytes).unwrap();
            let doc = Doc::new();
            let mut txn = doc.transact_mut();
            txn.apply_update(update).unwrap();
        }
        let decode_duration = decode_started.elapsed();
        let decoded_alloc = ALLOCATED_BYTES.load(Ordering::Relaxed) - decode_alloc;

        let setup = PostgresStore::open(&url).unwrap();
        for (page_id, bytes) in &documents {
            setup
                .persist_cluster_crdt_document(&workspace_id, page_id, bytes)
                .unwrap();
        }
        drop(setup);
        let hydrate_all = measure("hydrate_all_crdt_documents", &url, &mut reset, |store| {
            let loaded = store.cluster_crdt_documents(&workspace_id)?;
            assert_eq!(loaded.len(), pages);
            assert_eq!(
                loaded.iter().map(|(_, bytes)| bytes.len()).sum::<usize>(),
                total_document_bytes
            );
            Ok(())
        });
        let hydrate_one = measure("hydrate_one_crdt_document", &url, &mut reset, |store| {
            let loaded = store
                .load_cluster_crdt_document(&workspace_id, "page-0")?
                .expect("persisted CRDT document");
            assert!(!loaded.is_empty());
            Ok(())
        });
        println!(
            "scenario={label} pages={pages} blocks_per_page={blocks_per_page} documents={} encoded_bytes={total_document_bytes}",
            documents.len()
        );
        println!(
            "  crdt_encode_all: {:.2} ms alloc={} B",
            encode_duration.as_secs_f64() * 1000.0,
            encoded_alloc
        );
        println!(
            "  crdt_decode_all: {:.2} ms alloc={} B",
            decode_duration.as_secs_f64() * 1000.0,
            decoded_alloc
        );
        for measurement in [hydrate_all, hydrate_one] {
            let stats = measurement.stats;
            println!(
                "  {}: {:.2} ms alloc={} B wal={} B db_delta={} B ins={} upd={} del={} seq_scan={} idx_scan={} heap_blocks={}",
                measurement.label,
                measurement.duration_ms,
                measurement.allocated_bytes,
                measurement.wal_bytes,
                measurement.db_bytes_delta,
                stats.inserts,
                stats.updates,
                stats.deletes,
                stats.seq_scans,
                stats.idx_scans,
                stats.heap_blocks,
            );
        }
        reset.batch_execute(TRUNCATE).unwrap();
    }
}

#[derive(Clone)]
struct BenchmarkStore {
    inner: PostgresStore,
    projection_loads: Arc<AtomicUsize>,
    projection_delta_loads: Arc<AtomicUsize>,
    fail_loads: Arc<AtomicBool>,
    fail_next_write: Arc<AtomicBool>,
}

impl BenchmarkStore {
    fn new(inner: PostgresStore) -> Self {
        Self {
            inner,
            projection_loads: Arc::new(AtomicUsize::new(0)),
            projection_delta_loads: Arc::new(AtomicUsize::new(0)),
            fail_loads: Arc::new(AtomicBool::new(false)),
            fail_next_write: Arc::new(AtomicBool::new(false)),
        }
    }

    fn loads(&self) -> usize {
        self.projection_loads.load(Ordering::SeqCst)
    }

    fn delta_loads(&self) -> usize {
        self.projection_delta_loads.load(Ordering::SeqCst)
    }

    fn set_fail_loads(&self, fail: bool) {
        self.fail_loads.store(fail, Ordering::SeqCst);
    }

    fn fail_next_write(&self) {
        self.fail_next_write.store(true, Ordering::SeqCst);
    }
}

impl WorkspaceStore for BenchmarkStore {
    fn persist(&self, workspace: &Workspace) -> io::Result<()> {
        WorkspaceStore::persist(&self.inner, workspace)
    }

    fn load(&self) -> io::Result<Option<Workspace>> {
        if self.fail_loads.load(Ordering::SeqCst) {
            return Err(io::Error::other(
                "benchmark injected workspace load failure",
            ));
        }
        WorkspaceStore::load(&self.inner)
    }
}

impl CollabStore for BenchmarkStore {
    fn persist(&self, state: &CollabState) -> io::Result<()> {
        CollabStore::persist(&self.inner, state)
    }

    fn load(&self) -> io::Result<Option<CollabState>> {
        if self.fail_loads.load(Ordering::SeqCst) {
            return Err(io::Error::other(
                "benchmark injected collaboration load failure",
            ));
        }
        CollabStore::load(&self.inner)
    }
}

impl SnapshotStore for BenchmarkStore {
    fn persist_snapshots(&self, workspace: &Workspace, collab: &CollabState) -> io::Result<()> {
        self.inner.persist_snapshots(workspace, collab)
    }

    fn persist_page(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
    ) -> io::Result<()> {
        self.inner.persist_page(workspace, collab, page_id)
    }

    fn persist_block(
        &self,
        workspace: &Workspace,
        collab: &CollabState,
        page_id: &str,
        block_id: &str,
    ) -> io::Result<()> {
        self.inner
            .persist_block(workspace, collab, page_id, block_id)
    }
}

impl ClusterDocumentStore for BenchmarkStore {
    fn persist_cluster_documents_fenced(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        self.inner.persist_cluster_documents_fenced(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
        )
    }

    fn persist_cluster_documents_fenced_scoped(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &ClusterWriteScope,
    ) -> io::Result<()> {
        self.inner.persist_cluster_documents_fenced_scoped(
            context,
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
            scope,
        )
    }

    fn persist_cluster_documents_fenced_scoped_revisions(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
        scope: &ClusterWriteScope,
    ) -> io::Result<Option<ClusterRevisions>> {
        if self.fail_next_write.swap(false, Ordering::SeqCst) {
            return Err(io::Error::other("benchmark injected persistence failure"));
        }
        self.inner
            .persist_cluster_documents_fenced_scoped_revisions(
                context,
                workspace_id,
                workspace,
                collab,
                publication,
                outcome,
                crdt,
                scope,
            )
    }

    fn persist_cluster_documents(
        &self,
        workspace_id: &str,
        workspace: Option<&Workspace>,
        collab: &CollabState,
        publication: &ClusterPublication,
        outcome: Option<&ClusterMutationOutcome>,
        crdt: &ClusterCrdtChanges,
    ) -> io::Result<()> {
        self.inner.persist_cluster_documents(
            workspace_id,
            workspace,
            collab,
            publication,
            outcome,
            crdt,
        )
    }

    fn cluster_mutation_outcome(
        &self,
        workspace_id: &str,
        member_id: &str,
        id: &str,
    ) -> io::Result<Option<ClusterMutationOutcome>> {
        self.inner
            .cluster_mutation_outcome(workspace_id, member_id, id)
    }

    fn pending_cluster_publications(
        &self,
        workspace_id: &str,
        limit: usize,
    ) -> io::Result<Vec<ClusterPublication>> {
        self.inner.pending_cluster_publications(workspace_id, limit)
    }

    fn acknowledge_cluster_publication(&self, workspace_id: &str, id: &str) -> io::Result<()> {
        self.inner.acknowledge_cluster_publication(workspace_id, id)
    }

    fn load_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
    ) -> io::Result<Option<Vec<u8>>> {
        self.inner.load_cluster_crdt_document(workspace_id, page_id)
    }

    fn persist_cluster_crdt_document(
        &self,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        self.inner
            .persist_cluster_crdt_document(workspace_id, page_id, update)
    }

    fn persist_cluster_crdt_document_fenced(
        &self,
        context: &ClusterWriteContext,
        workspace_id: &str,
        page_id: &str,
        update: &[u8],
    ) -> io::Result<()> {
        self.inner
            .persist_cluster_crdt_document_fenced(context, workspace_id, page_id, update)
    }

    fn load_cluster_snapshot(&self) -> io::Result<Option<ClusterSnapshot>> {
        if self.fail_loads.load(Ordering::SeqCst) {
            return Err(io::Error::other("benchmark injected snapshot load failure"));
        }
        self.projection_loads.fetch_add(1, Ordering::SeqCst);
        self.inner.load_cluster_snapshot()
    }

    fn load_cluster_projection(&self) -> io::Result<Option<ClusterProjectionSnapshot>> {
        if self.fail_loads.load(Ordering::SeqCst) {
            return Err(io::Error::other(
                "benchmark injected projection load failure",
            ));
        }
        self.projection_loads.fetch_add(1, Ordering::SeqCst);
        self.inner.load_cluster_projection()
    }

    fn cluster_revisions(&self) -> io::Result<Option<ClusterRevisions>> {
        self.inner.cluster_revisions()
    }

    fn load_cluster_projection_delta(
        &self,
        previous: &ClusterRevisions,
        known_page_markers: &[ion_of_notes::store::ClusterPageMarker],
    ) -> io::Result<Option<ion_of_notes::store::ClusterProjectionDelta>> {
        if self.fail_loads.load(Ordering::SeqCst) {
            return Err(io::Error::other(
                "benchmark injected projection delta load failure",
            ));
        }
        let delta = self
            .inner
            .load_cluster_projection_delta(previous, known_page_markers)?;
        if delta.is_some() {
            self.projection_delta_loads.fetch_add(1, Ordering::SeqCst);
        }
        Ok(delta)
    }

    fn cluster_crdt_documents(&self, workspace_id: &str) -> io::Result<Vec<(String, Vec<u8>)>> {
        self.inner.cluster_crdt_documents(workspace_id)
    }
}

fn clustered_node(
    store: &BenchmarkStore,
    workspace: &Workspace,
    collab: &CollabState,
    node_id: &str,
) -> WorkspaceServer {
    let shared = std::sync::Arc::new(
        store
            .inner
            .shared_adapters()
            .with_lease_ttl(std::time::Duration::from_secs(30)),
    );
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace.clone(),
        collab.clone(),
        store.clone(),
        store.clone(),
        NoAuthStore,
    );
    server.use_cluster_document_store(store.clone());
    server.configure_rate_limits(1_000_000, 1_000_000, std::time::Duration::from_secs(60));
    server.attach_cluster(ClusterWiring::new(
        node_id,
        shared.clone(),
        shared.clone(),
        shared.clone(),
        shared,
    ));
    server
}

fn request_page_patch(
    server: &mut WorkspaceServer,
    page_id: &str,
    title: &str,
) -> (f64, usize, u16) {
    let mut page = server
        .workspace
        .page(page_id)
        .expect("page for clustered request")
        .clone();
    page.title = title.to_string();
    let body = serde_json::to_string(&page).unwrap();
    let request = ApiRequest::new(Method::Patch, format!("/api/pages/{page_id}"), Some(body))
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}"));
    let before = ALLOCATED_BYTES.load(Ordering::Relaxed);
    let started = Instant::now();
    let response = server.handle(&request);
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed) - before;
    (elapsed, allocated, response.status)
}

fn request_page_get(server: &mut WorkspaceServer, page_id: &str) -> (f64, usize, u16) {
    let request = ApiRequest::new(Method::Get, format!("/api/pages/{page_id}"), None)
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}"));
    let before = ALLOCATED_BYTES.load(Ordering::Relaxed);
    let started = Instant::now();
    let response = server.handle(&request);
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed) - before;
    (elapsed, allocated, response.status)
}

/// Nearest-rank percentile: rank = ceil(percent / 100 * n), 1-based.
/// With at least 20 samples p95 is the second-highest observation rather than
/// the maximum (spec 535).
fn percentile(samples: &mut [f64], percent: usize) -> f64 {
    assert!(!samples.is_empty(), "percentile requires samples");
    assert!((1..=100).contains(&percent), "percentile out of range");
    samples.sort_by(|a, b| a.total_cmp(b));
    let rank = (samples.len() * percent).div_ceil(100).max(1);
    samples[rank.saturating_sub(1).min(samples.len() - 1)]
}

const CLUSTERED_P95_MIN_SAMPLES: usize = 20;

fn assert_meaningful_samples(label: &str, samples: &[f64]) {
    assert!(
        samples.len() >= CLUSTERED_P95_MIN_SAMPLES,
        "{label} sample population {} is below the minimum {CLUSTERED_P95_MIN_SAMPLES} for a meaningful p95",
        samples.len()
    );
}

#[test]
fn clustered_percentile_uses_nearest_rank() {
    let mut samples: Vec<f64> = (1..=20).map(|value| value as f64).collect();
    assert_eq!(percentile(&mut samples, 50), 10.0);
    assert_eq!(percentile(&mut samples, 95), 19.0);
    assert_eq!(percentile(&mut samples, 100), 20.0);
    let mut three = vec![1.0, 2.0, 3.0];
    assert_eq!(percentile(&mut three, 95), 3.0);
}

#[test]
fn postgres_clustered_request_path_matrix() {
    if std::env::var("ION_OF_NOTES_POSTGRES_PERF").ok().as_deref() != Some("1") {
        eprintln!("SKIPPED: clustered request benchmark requires ION_OF_NOTES_POSTGRES_PERF=1");
        return;
    }
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let filter: Option<Vec<String>> = std::env::var("ION_OF_NOTES_POSTGRES_PERF_SCENARIOS")
        .ok()
        .map(|value| {
            value
                .split(',')
                .map(|name| name.trim().to_ascii_lowercase())
                .filter(|name| !name.is_empty())
                .collect()
        });
    let scenarios = [
        ("clustered_small", 10usize, 100usize),
        ("clustered_typical", 100, 5_000),
        ("clustered_large", 1_000, 50_000),
    ];
    for (label, pages, blocks) in scenarios {
        if filter
            .as_ref()
            .is_some_and(|selected| !selected.iter().any(|name| name == label))
        {
            continue;
        }
        drop(PostgresStore::open(&url).expect("open schema before benchmark"));
        let mut reset = postgres::Client::connect(&url, postgres::NoTls).unwrap();
        reset.batch_execute(TRUNCATE).unwrap();
        reset
            .batch_execute("SET stats_fetch_consistency = 'none'")
            .unwrap();
        const SEQUENTIAL_SAMPLES: usize = 20;
        const ALTERNATING_PAIRS: usize = 20;
        const WARM_READ_SAMPLES: usize = 20;
        const COLD_READ_SAMPLES: usize = 20;
        const PEER_INVALIDATED_SAMPLES: usize = 20;
        const RECOVERY_SAMPLES: usize = 20;
        const CRDT_INCREMENTAL_SAMPLES: usize = 20;
        const CRDT_FULL_STATE_SAMPLES: usize = 20;
        let blocks_per_page = blocks / pages.max(1);
        let workspace = workspace_fixture(pages, blocks_per_page);
        assert_eq!(
            workspace.pages.len(),
            pages,
            "fixture page cardinality must match the scenario"
        );
        let fixture_blocks: usize = workspace.pages.iter().map(|page| page.blocks.len()).sum();
        assert_eq!(
            fixture_blocks, blocks,
            "fixture block cardinality must match the scenario (pages x blocks_per_page)"
        );
        let collab = CollabState::new();
        let setup = PostgresStore::open(&url).unwrap();
        setup.persist_snapshots(&workspace, &collab).unwrap();
        drop(setup);
        let store_a = BenchmarkStore::new(setup_store(&url));
        let store_b = BenchmarkStore::new(setup_store(&url));
        let persisted = WorkspaceStore::load(&store_a)
            .unwrap()
            .expect("seeded workspace");
        assert_eq!(persisted.pages.len(), pages);
        assert_eq!(
            persisted
                .pages
                .iter()
                .map(|page| page.blocks.len())
                .sum::<usize>(),
            blocks
        );
        let mut node_a = clustered_node(&store_a, &workspace, &collab, "node-a");
        let mut node_b = clustered_node(&store_b, &workspace, &collab, "node-b");
        // Warm both projections.
        assert_eq!(request_page_get(&mut node_a, "page-0").2, 200);
        assert_eq!(request_page_get(&mut node_b, "page-0").2, 200);

        // Warm reads: repeated reads on a node whose projection is current.
        let mut warm_reads = Vec::new();
        let mut warm_read_alloc = Vec::new();
        let warm_loads_before = store_a.loads();
        for _ in 0..WARM_READ_SAMPLES {
            let (ms, bytes, status) = request_page_get(&mut node_a, "page-0");
            assert_eq!(status, 200);
            warm_reads.push(ms);
            warm_read_alloc.push(bytes as f64);
        }
        let warm_read_loads = store_a.loads() - warm_loads_before;

        // Cold reads: first read on a fresh node (no cached projection).
        let mut cold_reads = Vec::new();
        let mut cold_read_alloc = Vec::new();
        let mut cold_read_loads = 0usize;
        for _ in 0..COLD_READ_SAMPLES {
            let cold_store = BenchmarkStore::new(setup_store(&url));
            let mut cold_node = clustered_node(&cold_store, &workspace, &collab, "node-cold");
            let (ms, bytes, status) = request_page_get(&mut cold_node, "page-0");
            assert_eq!(status, 200);
            cold_read_loads += cold_store.loads();
            cold_reads.push(ms);
            cold_read_alloc.push(bytes as f64);
        }

        let mut sequential = Vec::new();
        let mut sequential_alloc = Vec::new();
        let sequential_loads_before = store_a.loads();
        for index in 0..SEQUENTIAL_SAMPLES {
            let (ms, bytes, status) =
                request_page_patch(&mut node_a, "page-0", &format!("Sequential edit {index}"));
            assert_eq!(status, 200);
            sequential.push(ms);
            sequential_alloc.push(bytes as f64);
        }
        let sequential_loads = store_a.loads() - sequential_loads_before;
        let last_sequential = format!("Sequential edit {}", SEQUENTIAL_SAMPLES - 1);
        assert_eq!(
            node_a.workspace.page("page-0").unwrap().title,
            last_sequential,
            "sequential mutations must be reflected in the final projection"
        );
        let mut alternating = Vec::new();
        let mut alternating_alloc = Vec::new();
        for index in 0..ALTERNATING_PAIRS {
            let (ms, bytes, status) =
                request_page_patch(&mut node_a, "page-0", &format!("Node A edit {index}"));
            assert_eq!(status, 200);
            alternating.push(ms);
            alternating_alloc.push(bytes as f64);
            let (ms, bytes, status) =
                request_page_patch(&mut node_b, "page-0", &format!("Node B edit {index}"));
            assert_eq!(status, 200);
            alternating.push(ms);
            alternating_alloc.push(bytes as f64);
        }
        let last_alternating = format!("Node B edit {}", ALTERNATING_PAIRS - 1);
        assert_eq!(
            node_b.workspace.page("page-0").unwrap().title,
            last_alternating
        );

        // Peer-invalidated reads: a peer changes the page, then this node's
        // previously warm projection must reload before serving the read.
        let mut peer_invalidated_reads = Vec::new();
        let mut peer_invalidated_read_alloc = Vec::new();
        let mut peer_invalidated_read_loads = 0usize;
        let mut peer_invalidated_delta_loads = 0usize;
        for index in 0..PEER_INVALIDATED_SAMPLES {
            let title = format!("Peer edit {index}");
            let (_, _, status) = request_page_patch(&mut node_b, "page-0", &title);
            assert_eq!(status, 200);
            let loads_before = store_a.loads();
            let deltas_before = store_a.delta_loads();
            let (ms, bytes, status) = request_page_get(&mut node_a, "page-0");
            assert_eq!(status, 200);
            peer_invalidated_read_loads += store_a.loads() - loads_before;
            peer_invalidated_delta_loads += store_a.delta_loads() - deltas_before;
            assert_eq!(
                node_a.workspace.page("page-0").unwrap().title,
                title,
                "peer-invalidated read must return the committed peer title"
            );
            peer_invalidated_reads.push(ms);
            peer_invalidated_read_alloc.push(bytes as f64);
        }
        let last_peer_edit = format!("Peer edit {}", PEER_INVALIDATED_SAMPLES - 1);

        // Recovery: a failed clustered write requires the next request to
        // perform a full authoritative reload before serving.
        let mut recovery = Vec::new();
        let mut recovery_alloc = Vec::new();
        let mut recovery_loads = 0usize;
        for index in 0..RECOVERY_SAMPLES {
            let rejected_title = format!("Rejected recovery edit {index}");
            store_a.set_fail_loads(true);
            store_a.fail_next_write();
            let (_, _, status) = request_page_patch(&mut node_a, "page-0", &rejected_title);
            assert!(
                !(200..300).contains(&status),
                "failed write returned {status}"
            );
            store_a.set_fail_loads(false);
            let loads_before = store_a.loads();
            let (ms, bytes, status) = request_page_get(&mut node_a, "page-0");
            assert_eq!(status, 200);
            recovery_loads += store_a.loads() - loads_before;
            assert_eq!(
                node_a.workspace.page("page-0").unwrap().title,
                last_peer_edit,
                "recovery must restore the authoritative title, not the rejected write"
            );
            recovery.push(ms);
            recovery_alloc.push(bytes as f64);
        }
        let persisted_after_recovery = WorkspaceStore::load(&store_a).unwrap().unwrap();
        assert_eq!(
            persisted_after_recovery.page("page-0").unwrap().title,
            last_peer_edit,
            "rejected recovery writes must never reach durable state"
        );
        assert_eq!(
            warm_read_loads, 0,
            "warm reads must reuse the current projection"
        );
        assert_eq!(
            cold_read_loads, COLD_READ_SAMPLES,
            "each cold node must perform exactly one projection load"
        );
        assert_eq!(
            peer_invalidated_read_loads, 0,
            "peer-invalidated reads must use incremental page deltas"
        );
        assert_eq!(
            peer_invalidated_delta_loads, PEER_INVALIDATED_SAMPLES,
            "each peer-invalidated read must load exactly one page delta"
        );
        assert_eq!(
            recovery_loads, RECOVERY_SAMPLES,
            "each required recovery read must reload exactly once"
        );
        assert_eq!(
            sequential_loads, 0,
            "sequential same-node writes must reuse the projection"
        );
        // Complete clustered CRDT update path on the same warm projection.
        use yrs::updates::decoder::Decode;
        use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};
        let client_doc = Doc::new();
        let (initial, _) = node_a
            .cluster_crdt_sync("page-0", None)
            .expect("initial clustered crdt sync");
        let update = Update::decode_v1(&initial).unwrap();
        client_doc.transact_mut().apply_update(update).unwrap();
        let block_id = workspace.page("page-0").unwrap().blocks[0].id.clone();
        let initial_text = workspace.page("page-0").unwrap().blocks[0].text.clone();
        let text_name = format!("block:{block_id}");
        let text_ref = client_doc.get_or_insert_text(text_name);
        // Incremental updates carry only the edit made since the client's
        // previous state vector (the normal collaborative path).
        let mut crdt_incremental = Vec::new();
        let mut crdt_incremental_alloc = Vec::new();
        let mut crdt_incremental_bytes = Vec::new();
        for index in 0..CRDT_INCREMENTAL_SAMPLES {
            let length = text_ref.get_string(&client_doc.transact()).len() as u32;
            let update = {
                let previous_state = client_doc.transact().state_vector();
                let mut txn = client_doc.transact_mut();
                text_ref.insert(&mut txn, length, &format!("inc{index}"));
                txn.encode_diff_v1(&previous_state)
            };
            crdt_incremental_bytes.push(update.len() as f64);
            let before = ALLOCATED_BYTES.load(Ordering::Relaxed);
            let started = Instant::now();
            node_a
                .cluster_apply_crdt_update("page-0", &update, "m-owner")
                .expect("clustered incremental crdt update");
            crdt_incremental.push(started.elapsed().as_secs_f64() * 1000.0);
            crdt_incremental_alloc.push((ALLOCATED_BYTES.load(Ordering::Relaxed) - before) as f64);
        }
        // Full-state updates encode the complete document from an empty state
        // vector; kept as a separate workload instead of mislabeling it as a
        // normal incremental edit.
        let mut crdt_full_state = Vec::new();
        let mut crdt_full_state_alloc = Vec::new();
        let mut crdt_full_state_bytes = Vec::new();
        for index in 0..CRDT_FULL_STATE_SAMPLES {
            let length = text_ref.get_string(&client_doc.transact()).len() as u32;
            let update = {
                let mut txn = client_doc.transact_mut();
                text_ref.insert(&mut txn, length, &format!("full{index}"));
                txn.encode_diff_v1(&StateVector::default())
            };
            crdt_full_state_bytes.push(update.len() as f64);
            let before = ALLOCATED_BYTES.load(Ordering::Relaxed);
            let started = Instant::now();
            node_a
                .cluster_apply_crdt_update("page-0", &update, "m-owner")
                .expect("clustered full-state crdt update");
            crdt_full_state.push(started.elapsed().as_secs_f64() * 1000.0);
            crdt_full_state_alloc.push((ALLOCATED_BYTES.load(Ordering::Relaxed) - before) as f64);
        }
        let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len().max(1) as f64;
        assert!(
            mean(&crdt_incremental_bytes) < mean(&crdt_full_state_bytes),
            "incremental CRDT updates must be smaller than full-state updates"
        );
        assert_meaningful_samples("sequential", &sequential);
        assert_meaningful_samples("alternating", &alternating);
        assert_meaningful_samples("warm_read", &warm_reads);
        assert_meaningful_samples("cold_read", &cold_reads);
        assert_meaningful_samples("peer_invalidated_read", &peer_invalidated_reads);
        assert_meaningful_samples("recovery", &recovery);
        assert_meaningful_samples("crdt_incremental", &crdt_incremental);
        assert_meaningful_samples("crdt_full_state", &crdt_full_state);
        let mut expected_text = initial_text;
        for index in 0..CRDT_INCREMENTAL_SAMPLES {
            expected_text.push_str(&format!("inc{index}"));
        }
        for index in 0..CRDT_FULL_STATE_SAMPLES {
            expected_text.push_str(&format!("full{index}"));
        }
        let stored_crdt = ClusterDocumentStore::load_cluster_crdt_document(
            &store_a,
            &workspace.settings.id,
            "page-0",
        )
        .unwrap()
        .expect("authoritative CRDT document");
        let verification_doc = Doc::new();
        verification_doc
            .transact_mut()
            .apply_update(Update::decode_v1(&stored_crdt).unwrap())
            .unwrap();
        let stored_text = verification_doc
            .get_or_insert_text(format!("block:{block_id}"))
            .get_string(&verification_doc.transact());
        assert_eq!(
            stored_text, expected_text,
            "stored authoritative CRDT text must match the exact mutation sequence"
        );
        assert_eq!(
            node_a.workspace.page("page-0").unwrap().blocks[0].text,
            expected_text,
            "projected workspace text must match the authoritative CRDT content"
        );
        assert_eq!(
            WorkspaceStore::load(&store_a)
                .unwrap()
                .unwrap()
                .page("page-0")
                .unwrap()
                .title,
            last_peer_edit,
            "CRDT updates must not alter the unrelated page title"
        );
        println!(
            "scenario={label} pages={pages} blocks={blocks} samples=nearest_rank sequential_samples={} alternating_samples={} warm_read_samples={} cold_read_samples={} peer_invalidated_samples={} recovery_samples={} crdt_incremental_samples={} crdt_full_state_samples={} sequential_p50={:.2}ms sequential_p95={:.2}ms sequential_alloc={} alternating_p50={:.2}ms alternating_p95={:.2}ms alternating_alloc={} warm_read_p50={:.2}ms warm_read_p95={:.2}ms warm_read_alloc={} warm_read_loads={} cold_read_p50={:.2}ms cold_read_p95={:.2}ms cold_read_alloc={} cold_read_loads={} peer_invalidated_read_p50={:.2}ms peer_invalidated_read_p95={:.2}ms peer_invalidated_read_alloc={} peer_invalidated_read_loads={} peer_invalidated_delta_loads={} recovery_p50={:.2}ms recovery_p95={:.2}ms recovery_alloc={} recovery_loads={} crdt_incremental_p50={:.2}ms crdt_incremental_p95={:.2}ms crdt_incremental_alloc={} crdt_incremental_update_bytes={:.0} crdt_full_state_p50={:.2}ms crdt_full_state_p95={:.2}ms crdt_full_state_alloc={} crdt_full_state_update_bytes={:.0}",
            sequential.len(),
            alternating.len(),
            warm_reads.len(),
            cold_reads.len(),
            peer_invalidated_reads.len(),
            recovery.len(),
            crdt_incremental.len(),
            crdt_full_state.len(),
            percentile(&mut sequential, 50),
            percentile(&mut sequential, 95),
            sequential_alloc.iter().sum::<f64>() as usize / sequential_alloc.len().max(1),
            percentile(&mut alternating, 50),
            percentile(&mut alternating, 95),
            alternating_alloc.iter().sum::<f64>() as usize / alternating_alloc.len().max(1),
            percentile(&mut warm_reads, 50),
            percentile(&mut warm_reads, 95),
            warm_read_alloc.iter().sum::<f64>() as usize / warm_read_alloc.len().max(1),
            warm_read_loads,
            percentile(&mut cold_reads, 50),
            percentile(&mut cold_reads, 95),
            cold_read_alloc.iter().sum::<f64>() as usize / cold_read_alloc.len().max(1),
            cold_read_loads,
            percentile(&mut peer_invalidated_reads, 50),
            percentile(&mut peer_invalidated_reads, 95),
            peer_invalidated_read_alloc.iter().sum::<f64>() as usize
                / peer_invalidated_read_alloc.len().max(1),
            peer_invalidated_read_loads,
            peer_invalidated_delta_loads,
            percentile(&mut recovery, 50),
            percentile(&mut recovery, 95),
            recovery_alloc.iter().sum::<f64>() as usize / recovery_alloc.len().max(1),
            recovery_loads,
            percentile(&mut crdt_incremental, 50),
            percentile(&mut crdt_incremental, 95),
            crdt_incremental_alloc.iter().sum::<f64>() as usize
                / crdt_incremental_alloc.len().max(1),
            mean(&crdt_incremental_bytes),
            percentile(&mut crdt_full_state, 50),
            percentile(&mut crdt_full_state, 95),
            crdt_full_state_alloc.iter().sum::<f64>() as usize / crdt_full_state_alloc.len().max(1),
            mean(&crdt_full_state_bytes),
        );
        reset.batch_execute(TRUNCATE).unwrap();
    }
}

fn setup_store(url: &str) -> PostgresStore {
    PostgresStore::open(url).expect("open benchmark store")
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[test]
fn postgres_server_lock_hold_during_worker_coordination() {
    if std::env::var("ION_OF_NOTES_POSTGRES_PERF").ok().as_deref() != Some("1") {
        eprintln!(
            "SKIPPED: PostgreSQL worker lock benchmark requires ION_OF_NOTES_POSTGRES_PERF=1"
        );
        return;
    }
    let Some(url) = common::postgres_test_url() else {
        return;
    };
    let filter: Option<Vec<String>> = std::env::var("ION_OF_NOTES_POSTGRES_PERF_SCENARIOS")
        .ok()
        .map(|value| {
            value
                .split(',')
                .map(|name| name.trim().to_ascii_lowercase())
                .filter(|name| !name.is_empty())
                .collect()
        });
    if filter
        .as_ref()
        .is_some_and(|selected| !selected.iter().any(|name| name == "worker_lock"))
    {
        return;
    }
    let mut reset = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    drop(PostgresStore::open(&url).expect("open schema before benchmark"));
    reset.batch_execute(TRUNCATE).unwrap();
    let workspace = workspace_fixture(1, 1);
    let collab = CollabState::new();
    let setup = PostgresStore::open(&url).unwrap();
    setup.persist_snapshots(&workspace, &collab).unwrap();
    drop(setup);
    let store = BenchmarkStore::new(setup_store(&url));
    let server = Arc::new(std::sync::Mutex::new(clustered_node(
        &store, &workspace, &collab, "node-a",
    )));

    let wiring = {
        let guard = server.lock().expect("server lock");
        guard.cluster_wiring().expect("cluster wiring")
    };
    const HEALTHY_SAMPLES: usize = 20;
    let mut claim = Vec::new();
    let mut renew = Vec::new();
    let mut release = Vec::new();
    let mut cycle = Vec::new();
    for index in 0..HEALTHY_SAMPLES {
        let now = now_ms();
        let job = format!("bench-lock-{index}");
        let cycle_started = Instant::now();
        let claim_started = Instant::now();
        let lease = wiring
            .claim_worker(&job, now, 60_000)
            .unwrap()
            .expect("claim");
        claim.push(claim_started.elapsed().as_secs_f64() * 1000.0);
        let renew_started = Instant::now();
        let renewed = wiring
            .renew_worker(&lease, now, 60_000)
            .unwrap()
            .expect("renew");
        renew.push(renew_started.elapsed().as_secs_f64() * 1000.0);
        let release_started = Instant::now();
        wiring.release_worker(&renewed).unwrap();
        release.push(release_started.elapsed().as_secs_f64() * 1000.0);
        cycle.push(cycle_started.elapsed().as_secs_f64() * 1000.0);
    }

    // Worker coordination now uses cloned wiring outside the shared server
    // mutex. A competing request-style waiter acquires the mutex while the
    // contended renewal is still blocked on the locked lease row.
    let contended_lease = wiring
        .claim_worker("bench-lock-contended", now_ms(), 60_000)
        .unwrap()
        .expect("contended claim");
    let lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_worker_leases
         WHERE job_id = 'bench-lock-contended' FOR UPDATE",
    );
    let worker_wiring = wiring.clone();
    let worker_lease = contended_lease.clone();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let started = Instant::now();
        let result = worker_wiring.renew_worker(&worker_lease, now_ms(), 60_000);
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        done_tx.send(elapsed).expect("report worker hold");
        result
    });
    common::postgres_interleaving::wait_for_blocked_sessions(
        &url,
        1,
        "cluster_worker_leases",
        std::time::Duration::from_secs(5),
    );
    let waiter_server = Arc::clone(&server);
    let (waiter_tx, waiter_rx) = std::sync::mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let started = Instant::now();
        let _guard = waiter_server.lock().expect("waiter server lock");
        waiter_tx
            .send(started.elapsed().as_secs_f64() * 1000.0)
            .expect("report waiter block");
    });
    let waiter_blocked_ms = waiter_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("waiter acquired server lock while coordination was blocked");
    waiter.join().expect("waiter thread");
    lock.release();
    let contended_renew_hold_ms = done_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("contended renewal completed");
    let _renewed = worker
        .join()
        .expect("renew worker")
        .expect("renew result")
        .expect("renewed lease");

    // Contended release uses bounded cleanup outside the server lock.
    let release_lease = wiring
        .claim_worker("bench-lock-release", now_ms(), 60_000)
        .unwrap()
        .expect("release claim");
    let release_lock = common::postgres_interleaving::DatabaseRowLock::hold(
        &url,
        "SELECT 1 FROM cluster_worker_leases
         WHERE job_id = 'bench-lock-release' FOR UPDATE",
    );
    let started = Instant::now();
    wiring.release_worker(&release_lease).unwrap();
    let contended_release_hold_ms = started.elapsed().as_secs_f64() * 1000.0;
    release_lock.release();

    reset.batch_execute(TRUNCATE).unwrap();
    println!(
        "scenario=worker_lock samples={HEALTHY_SAMPLES} claim_p50={:.2}ms claim_p95={:.2}ms renew_p50={:.2}ms renew_p95={:.2}ms release_p50={:.2}ms release_p95={:.2}ms cycle_p50={:.2}ms cycle_p95={:.2}ms contended_renew_hold_ms={:.2} waiter_blocked_ms={:.2} contended_release_hold_ms={:.2}",
        percentile(&mut claim, 50),
        percentile(&mut claim, 95),
        percentile(&mut renew, 50),
        percentile(&mut renew, 95),
        percentile(&mut release, 50),
        percentile(&mut release, 95),
        percentile(&mut cycle, 50),
        percentile(&mut cycle, 95),
        contended_renew_hold_ms,
        waiter_blocked_ms,
        contended_release_hold_ms,
    );
}
