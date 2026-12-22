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

use ion_of_notes::cluster::{ClusterPublication, ClusterWriteContext, ClusterWriteScope};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
use ion_of_notes::store::{ClusterCrdtChanges, ClusterDocumentStore, PostgresStore, SnapshotStore};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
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
        store.persist_cluster_documents_fenced_scoped(
            &context,
            &workspace_id,
            Some(&candidate3),
            &collab,
            &publication("perf-full"),
            None,
            &ClusterCrdtChanges::default(),
            &ClusterWriteScope::Full,
        )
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
