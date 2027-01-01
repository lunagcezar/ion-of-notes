//! Opt-in contention harness for the single workspace lock (spec-126).
//!
//! Run with:
//! `ION_OF_NOTES_LOAD=1 cargo test --no-default-features --test load -- --nocapture`
//!
//! The default test is a no-op so the normal gate stays deterministic and fast.
//! The harness measures read and write latency while several threads contend
//! for the same `WorkspaceServer`; it is a measurement tool, not a hard
//! latency gate.

use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
use ion_of_notes::server::{ApiRequest, Method, RequestTransport, WorkspaceServer};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const PAGES: usize = 1_000;
const BLOCKS_PER_PAGE: usize = 10;
const THREADS: usize = 8;
const ITERATIONS: usize = 100;

#[test]
fn concurrent_reads_and_writes_measure_the_workspace_lock() {
    if std::env::var_os("ION_OF_NOTES_LOAD").is_none() {
        return;
    }

    let mut workspace = Workspace::new("load");
    for page_index in 0..PAGES {
        let id = format!("load-{page_index}");
        let mut page = Page::new(id, format!("Load {page_index}"), "");
        page.blocks = (0..BLOCKS_PER_PAGE)
            .map(|block_index| {
                Block::new(
                    format!("load-{page_index}-b{block_index}"),
                    BlockKind::Paragraph,
                    "A paragraph used by the contention harness.",
                )
            })
            .collect();
        workspace.add_page(page).expect("unique load page");
    }

    let server = Arc::new(Mutex::new(WorkspaceServer::new(workspace)));
    let edit_body = Arc::new(
        serde_json::to_string(
            &server
                .lock()
                .expect("lock")
                .workspace
                .page("load-0")
                .cloned(),
        )
        .unwrap_or_default(),
    );
    let durations = Arc::new(Mutex::new(Vec::with_capacity(THREADS * ITERATIONS)));

    let mut handles = Vec::new();
    for thread_index in 0..THREADS {
        let server = Arc::clone(&server);
        let durations = Arc::clone(&durations);
        let edit_body = Arc::clone(&edit_body);
        handles.push(thread::spawn(move || {
            for iteration in 0..ITERATIONS {
                let request = if (thread_index + iteration) % 2 == 0 {
                    ApiRequest::new(Method::Get, "/api/pages", None)
                } else {
                    ApiRequest::new(
                        Method::Patch,
                        "/api/pages/load-0",
                        Some(edit_body.as_ref().clone()),
                    )
                };
                let started = Instant::now();
                let response = server.lock().expect("lock").handle(&request);
                let elapsed = started.elapsed();
                assert!(
                    (200..300).contains(&response.status),
                    "{} {} returned {}",
                    request.method.as_str(),
                    request.path,
                    response.status
                );
                durations.lock().expect("durations").push(elapsed);
            }
        }));
    }
    for handle in handles {
        handle.join().expect("load thread");
    }

    let mut samples = durations.lock().expect("durations").clone();
    samples.sort_unstable();
    let percentile = |percent: usize| {
        let index = (samples.len().saturating_sub(1) * percent) / 100;
        samples[index]
    };
    println!(
        "load: pages={PAGES} blocks={} threads={THREADS} iterations={ITERATIONS} p50={:?} p95={:?} max={:?}",
        PAGES * BLOCKS_PER_PAGE,
        percentile(50),
        percentile(95),
        samples.last().copied().unwrap_or(Duration::ZERO)
    );
}

#[test]
fn concurrent_sqlite_incremental_writes_report_contention_tail() {
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::server::{API_VERSION, Envelope};
    use ion_of_notes::store::{SnapshotStore, SqliteStore};

    if std::env::var("ION_OF_NOTES_CONTENTION_PERF").as_deref() != Ok("1") {
        return;
    }
    let pages = std::env::var("ION_OF_NOTES_CONTENTION_PAGES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(100);
    let threads = std::env::var("ION_OF_NOTES_CONTENTION_THREADS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(4);
    let iterations = std::env::var("ION_OF_NOTES_CONTENTION_ITERATIONS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(10);
    let directory = std::env::temp_dir().join(format!(
        "ion-of-notes-contention-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let db = directory.join("contention.sqlite");
    let workspace: Vec<Page> = (0..pages)
        .map(|index| {
            let id = format!("contention-{index}");
            let mut page = Page::new(&id, format!("Page {index}"), "");
            page.blocks = vec![Block::new(
                format!("{id}-b0"),
                BlockKind::Paragraph,
                format!("body {index}"),
            )];
            page
        })
        .collect();
    let mut initial = Workspace::new("contention");
    initial.replace_pages(workspace);
    initial.bump_version();
    let seed = SqliteStore::open(&db).unwrap();
    seed.persist_snapshots(&initial, &CollabState::new())
        .unwrap();
    drop(seed);
    let store = SqliteStore::open(&db).unwrap();
    let loaded = store.load_workspace().unwrap().unwrap();
    let mut server =
        WorkspaceServer::with_stores(loaded, CollabState::new(), store.clone(), store.clone());
    server.use_snapshot_store(store);
    let server = Arc::new(Mutex::new(server));
    let durations = Arc::new(Mutex::new(Vec::with_capacity(threads * iterations)));
    let started = Instant::now();
    let mut handles = Vec::new();
    for thread_index in 0..threads {
        let server = Arc::clone(&server);
        let durations = Arc::clone(&durations);
        handles.push(thread::spawn(move || {
            let page_id = format!("contention-{}", thread_index % pages);
            let mut page = {
                let guard = server.lock().expect("lock");
                guard.workspace.page(&page_id).cloned().expect("page")
            };
            for iteration in 0..iterations {
                page.title = format!("Thread {thread_index} edit {iteration}");
                let request = ApiRequest::new(
                    Method::Patch,
                    format!("/api/v2/pages/{page_id}"),
                    Some(serde_json::to_string(&page).unwrap()),
                )
                .with_header("ion-of-notes-version", API_VERSION)
                .with_header("authorization", "Bearer owner-token")
                .with_header("Idempotency-Key", uuid::Uuid::new_v4().to_string());
                let started = Instant::now();
                let response = server.lock().expect("lock").handle(&request);
                let elapsed = started.elapsed();
                assert_eq!(response.status, 200, "{}", response.body);
                let envelope: Envelope<Page> = serde_json::from_str(&response.body).unwrap();
                page = envelope.data.expect("page");
                durations.lock().expect("durations").push(elapsed);
            }
        }));
    }
    for handle in handles {
        handle.join().expect("contention thread");
    }
    let total = started.elapsed();
    let mut samples = durations.lock().expect("durations").clone();
    samples.sort_unstable();
    let percentile = |percent: usize| {
        let index = (samples.len().saturating_sub(1) * percent) / 100;
        samples[index]
    };
    let writes = threads * iterations;
    println!(
        "contention: pages={pages} threads={threads} writes={writes} total_ms={:.2} writes_per_sec={:.1} p50_ms={:.3} p95_ms={:.3} max_ms={:.3} store=sqlite",
        total.as_secs_f64() * 1000.0,
        writes as f64 / total.as_secs_f64().max(f64::EPSILON),
        percentile(50).as_secs_f64() * 1000.0,
        percentile(95).as_secs_f64() * 1000.0,
        samples.last().unwrap().as_secs_f64() * 1000.0
    );
    let persisted = SqliteStore::open(&db)
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    assert_eq!(
        persisted.compute_revision_digest(),
        persisted.revision_digest
    );
    for thread_index in 0..threads {
        let page = persisted
            .page(&format!("contention-{}", thread_index % pages))
            .unwrap();
        assert!(
            page.title
                .starts_with(&format!("Thread {thread_index} edit "))
        );
    }
    drop(server);
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn independent_sqlite_servers_report_writer_contention() {
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::server::{API_VERSION, Envelope};
    use ion_of_notes::store::{SnapshotStore, SqliteStore};

    if std::env::var_os("ION_OF_NOTES_INDEPENDENT_WRITER_PERF").is_none() {
        return;
    }
    let pages = std::env::var("ION_OF_NOTES_INDEPENDENT_WRITER_PAGES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(100);
    let threads = std::env::var("ION_OF_NOTES_INDEPENDENT_WRITER_THREADS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(4);
    let iterations = std::env::var("ION_OF_NOTES_INDEPENDENT_WRITER_ITERATIONS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(10);
    let directory = std::env::temp_dir().join(format!(
        "ion-of-notes-independent-writers-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let db = directory.join("independent.sqlite");
    let mut initial = Workspace::new("independent-writers");
    initial.replace_pages(
        (0..pages)
            .map(|index| {
                let id = format!("independent-{index}");
                let mut page = Page::new(&id, format!("Independent {index}"), "");
                page.blocks = vec![Block::new(
                    format!("{id}-b0"),
                    BlockKind::Paragraph,
                    format!("independent body {index}"),
                )];
                page
            })
            .collect(),
    );
    initial.ensure_data_sources();
    initial.ensure_views();
    initial.bump_version();
    let seed = SqliteStore::open(&db).unwrap();
    seed.persist_snapshots(&initial, &CollabState::new())
        .unwrap();
    drop(seed);
    let started = Instant::now();
    let durations = Arc::new(Mutex::new(Vec::with_capacity(threads * iterations)));
    let mut handles = Vec::new();
    for thread_index in 0..threads {
        let db = db.clone();
        let durations = Arc::clone(&durations);
        handles.push(thread::spawn(move || {
            let store = SqliteStore::open(&db).expect("independent store");
            let loaded = store.load_workspace().expect("load").expect("workspace");
            let collab = store
                .load_collab()
                .expect("collab")
                .unwrap_or_else(CollabState::new);
            let mut server =
                WorkspaceServer::with_stores(loaded, collab, store.clone(), store.clone());
            server.use_snapshot_store(store);
            let page_id = format!("independent-{}", thread_index % pages);
            let mut page = server.workspace.page(&page_id).cloned().expect("page");
            for iteration in 0..iterations {
                page.title = format!("Independent writer {thread_index} edit {iteration}");
                let request = ApiRequest::new(
                    Method::Patch,
                    format!("/api/v2/pages/{page_id}"),
                    Some(serde_json::to_string(&page).unwrap()),
                )
                .with_header("ion-of-notes-version", API_VERSION)
                .with_header("authorization", "Bearer owner-token")
                .with_header("Idempotency-Key", uuid::Uuid::new_v4().to_string());
                let started = Instant::now();
                let response = server.handle(&request);
                durations.lock().expect("durations").push(started.elapsed());
                assert_eq!(response.status, 200, "{}", response.body);
                let envelope: Envelope<ion_of_notes::model::Page> =
                    serde_json::from_str(&response.body).unwrap();
                page = envelope.data.expect("saved page");
            }
            server
                .flush_persistence()
                .expect("flush independent writer");
        }));
    }
    for handle in handles {
        handle.join().expect("independent writer thread");
    }
    let total = started.elapsed();
    let mut samples = durations.lock().expect("durations").clone();
    samples.sort_unstable();
    let percentile = |percent: usize| {
        let index = (samples.len().saturating_sub(1) * percent) / 100;
        samples[index]
    };
    let writes = threads * iterations;
    println!(
        "independent-writer contention: pages={pages} threads={threads} writes={writes} total_ms={:.2} writes_per_sec={:.1} p50_ms={:.3} p95_ms={:.3} max_ms={:.3} store=sqlite-independent",
        total.as_secs_f64() * 1000.0,
        writes as f64 / total.as_secs_f64().max(f64::EPSILON),
        percentile(50).as_secs_f64() * 1000.0,
        percentile(95).as_secs_f64() * 1000.0,
        samples.last().unwrap().as_secs_f64() * 1000.0
    );
    let persisted = SqliteStore::open(&db)
        .unwrap()
        .load_workspace()
        .unwrap()
        .unwrap();
    for thread_index in 0..threads {
        let page = persisted
            .page(&format!("independent-{}", thread_index % pages))
            .unwrap();
        assert!(
            page.title
                .starts_with(&format!("Independent writer {thread_index} edit ")),
            "independent writer page {thread_index} was not persisted: {}",
            page.title
        );
    }
    let _ = std::fs::remove_dir_all(directory);
}
