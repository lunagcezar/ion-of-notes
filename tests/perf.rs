//! Deterministic performance harness (opt-in).
//!
//! The functional suite is not a benchmark. This crate builds workspaces at
//! 1k, 10k and 50k blocks. It measures JSON load/serialize, search, page
//! lookup, CRDT sync, preview generation and snapshot preparation.
//!
//! It is opt-in because timing assertions are machine dependent and the large
//! fixtures would slow the default gate:
//!
//! ```text
//! ION_OF_NOTES_PERF=1 cargo test --no-default-features --test perf -- --nocapture
//! ```
//!
//! The assertions are correctness assertions (round-trip equality, non-empty
//! results, a merged CRDT update); the printed timings are the measurement.

mod common;

use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
use ion_of_notes::server::WorkspaceServer;
use ion_of_notes::store::{
    CollabStore, JsonCollabStore, JsonStore, SnapshotStore, SqliteStore, WorkspaceStore,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

mod websocket_history;

/// Build `pages` pages of `blocks_per_page` paragraph blocks.
fn workspace_with_blocks(pages: usize, blocks_per_page: usize) -> Workspace {
    let mut workspace = Workspace::new("perf");
    for page in 0..pages {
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
        workspace.add_page(model).expect("perf fixture page");
    }
    workspace
}

fn timed<T>(label: &str, run: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = run();
    let elapsed = start.elapsed();
    println!("{label}: {:.1} ms", elapsed.as_secs_f64() * 1000.0);
    value
}

fn measure_hot_path<T>(label: &str, run: impl Fn() -> T) {
    const SAMPLES: usize = 40;
    black_box(run());
    let mut samples = [Duration::ZERO; SAMPLES];
    for elapsed in &mut samples {
        let start = Instant::now();
        let value = black_box(run());
        *elapsed = start.elapsed();
        drop(value);
    }
    samples.sort_unstable();
    let micros = |index: usize| samples[index].as_secs_f64() * 1_000_000.0;
    println!(
        "{label}: p50 {:.1} us, p95 {:.1} us",
        micros(19),
        micros(37)
    );
}

fn measure(pages: usize, blocks_per_page: usize) {
    let total = pages * blocks_per_page;
    println!("--- {pages} pages / {total} blocks ---");

    let workspace = workspace_with_blocks(pages, blocks_per_page);

    let json = timed("serialize", || {
        serde_json::to_string(&workspace).expect("serialize workspace")
    });

    let loaded: Workspace = timed("deserialize", || {
        serde_json::from_str(&json).expect("deserialize workspace")
    });
    assert_eq!(loaded.pages.len(), workspace.pages.len());
    assert_eq!(
        loaded
            .pages
            .iter()
            .map(|page| page.blocks.len())
            .sum::<usize>(),
        total
    );

    let hits = timed("search", || workspace.search("token7"));
    assert!(!hits.is_empty(), "search should find token7");

    let first = workspace.pages[0].id.clone();
    let page = timed("page lookup", || workspace.page(&first).cloned());
    assert!(page.is_some(), "first page must exist");

    let mut server = WorkspaceServer::new(workspace.clone());
    let (update, _) = timed("crdt sync", || {
        server.crdt_sync(&first, None).expect("crdt sync")
    });
    assert!(!update.is_empty(), "crdt sync should return an update");

    let first_page = workspace.page(&first).expect("first page");
    assert_eq!(
        first_page.plain_text_prefix(220),
        first_page
            .plain_text()
            .chars()
            .take(220)
            .collect::<String>()
    );
    measure_hot_path("bounded preview", || first_page.plain_text_prefix(220));
    measure_hot_path("eager preview", || {
        first_page
            .plain_text()
            .chars()
            .take(220)
            .collect::<String>()
    });
    let collab = CollabState::new();
    measure_hot_path("workspace and seed collab clone", || {
        (workspace.clone(), collab.clone())
    });
    let mut history = collab;
    let mut revision = first_page.clone();
    for index in 0..ion_of_notes::collab::MAX_VERSIONS_PER_PAGE {
        revision.title = format!("Revision {index}");
        history.record_version(&revision, "m-owner");
    }
    measure_hot_path("workspace and populated collab clone", || {
        (workspace.clone(), history.clone())
    });
    measure_hot_path("snapshot clone and one page edit", || {
        let mut snapshot = workspace.clone();
        snapshot.page_mut(&first).unwrap().blocks[0].apply_plain_text("edited");
        snapshot
    });

    println!("json size: {:.1} KiB", json.len() as f64 / 1024.0);
}

#[test]
fn perf_crdt_long_lived_workload_matrix() {
    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        println!("CRDT long-lived benchmark skipped; set ION_OF_NOTES_PERF=1 to run");
        return;
    }
    use ion_of_notes::model::{PageProperty, PropertyType, PropertyValue, RichText};
    use ion_of_notes::server::CrdtStore;
    use yrs::updates::decoder::Decode;
    use yrs::updates::encoder::Encode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    fn measured<T>(label: &str, run: impl FnOnce() -> T) -> T {
        let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
        let started = Instant::now();
        let value = run();
        let elapsed = started.elapsed();
        let bytes = ALLOCATED_BYTES.load(Ordering::Relaxed) - allocated;
        println!(
            "{label}: {:.1} ms, {} allocated bytes",
            elapsed.as_secs_f64() * 1000.0,
            bytes
        );
        value
    }
    fn apply(doc: &Doc, bytes: &[u8]) {
        let update = Update::decode_v1(bytes).expect("decode update");
        doc.transact_mut()
            .apply_update(update)
            .expect("apply update");
    }

    // Long-lived document: alternating collaborative edits and authoritative
    // REST replacements across 16 rounds.
    let mut workspace = workspace_with_blocks(1, 20);
    let page_id = "page-0".to_string();
    let block_ids: Vec<String> = workspace
        .page(&page_id)
        .unwrap()
        .blocks
        .iter()
        .map(|block| block.id.clone())
        .collect();
    let store = CrdtStore::new();
    let (initial, _) = store.sync(&workspace, &page_id, None).unwrap();
    let initial_size = initial.len();
    let stale = Doc::new();
    apply(&stale, &initial);
    let stale_vector = stale.transact().state_vector().encode_v1();
    let editor = Doc::new();
    apply(&editor, &initial);
    let mut latencies = Vec::new();
    let mut allocations = Vec::new();
    for round in 0..16 {
        let text = editor.get_or_insert_text(format!("block:{}", block_ids[0]));
        let length = text.get_string(&editor.transact()).len() as u32;
        let update = {
            let mut txn = editor.transact_mut();
            text.insert(&mut txn, length, " collaborative");
            txn.encode_diff_v1(&StateVector::default())
        };
        store.apply_update(&workspace, &page_id, &update).unwrap();
        store.project(&mut workspace, &page_id).unwrap();
        {
            let page = workspace.page_mut(&page_id).unwrap();
            page.title = format!("Long-lived replacement {round}");
            page.blocks[1].apply_plain_text(format!("replacement body {round}"));
        }
        let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
        let started = Instant::now();
        store.reseed_page(&workspace, &page_id).unwrap();
        latencies.push(started.elapsed().as_secs_f64() * 1000.0);
        allocations.push(ALLOCATED_BYTES.load(Ordering::Relaxed) - allocated);
    }
    latencies.sort_by(|a, b| a.total_cmp(b));
    let (final_state, _) = store.sync(&workspace, &page_id, None).unwrap();
    println!(
        "crdt_long_lived rounds=16 initial_state={} final_state={} replacement_p50={:.2}ms replacement_p95={:.2}ms first_alloc={} last_alloc={}",
        initial_size,
        final_state.len(),
        latencies[latencies.len() / 2],
        latencies[(latencies.len() * 95 / 100).min(latencies.len() - 1)],
        allocations.first().copied().unwrap_or(0),
        allocations.last().copied().unwrap_or(0)
    );
    // Returning client with the original state vector catches up through all
    // edits and replacements without duplicate baseline operations.
    let (catchup, _) = store
        .sync(&workspace, &page_id, Some(&stale_vector))
        .unwrap();
    let catchup_len = catchup.len();
    measured("crdt_returning_client_catchup", || apply(&stale, &catchup));
    assert_eq!(
        stale
            .get_or_insert_text("title")
            .get_string(&stale.transact()),
        "Long-lived replacement 15"
    );
    println!("crdt_returning_client_catchup_bytes={catchup_len}");

    // Multiple simultaneous clients editing distinct blocks converge.
    let workspace_multi = workspace_with_blocks(1, 40);
    let store_multi = CrdtStore::new();
    let (seed, _) = store_multi.sync(&workspace_multi, "page-0", None).unwrap();
    let mut clients: Vec<Doc> = (0..4)
        .map(|_| {
            let doc = Doc::new();
            apply(&doc, &seed);
            doc
        })
        .collect();
    let mut updates = Vec::new();
    for (index, client) in clients.iter_mut().enumerate() {
        let text = client.get_or_insert_text(format!("block:page-0-b{index}"));
        let length = text.get_string(&client.transact()).len() as u32;
        let mut txn = client.transact_mut();
        text.insert(&mut txn, length, &format!(" client-{index}"));
        updates.push(txn.encode_diff_v1(&StateVector::default()));
    }
    measured("crdt_four_clients_apply", || {
        for update in &updates {
            store_multi
                .apply_update(&workspace_multi, "page-0", update)
                .unwrap();
        }
    });
    let (merged, _) = store_multi.sync(&workspace_multi, "page-0", None).unwrap();
    let verifier = Doc::new();
    apply(&verifier, &seed);
    for update in &updates {
        apply(&verifier, update);
    }
    apply(&verifier, &merged);
    for (index, block_id) in ["page-0-b0", "page-0-b1", "page-0-b2", "page-0-b3"]
        .iter()
        .enumerate()
    {
        assert!(
            verifier
                .get_or_insert_text(format!("block:{block_id}"))
                .get_string(&verifier.transact())
                .ends_with(&format!(" client-{index}"))
        );
    }

    // Nested blocks plus a large property map.
    let mut nested = Workspace::new("crdt-nested");
    let mut page = Page::new("nested", "Nested", "");
    for index in 0..32 {
        let mut parent = Block::new(
            format!("nested-{index}"),
            BlockKind::Paragraph,
            format!("parent {index}"),
        );
        parent.children = (0..2)
            .map(|child| {
                Block::new(
                    format!("nested-{index}-child-{child}"),
                    BlockKind::Paragraph,
                    format!("child {index}/{child}"),
                )
            })
            .collect();
        page.blocks.push(parent);
    }
    for index in 0..48 {
        page.properties.insert(
            format!("property-{index}"),
            PageProperty::new(
                format!("property-{index}"),
                PropertyType::RichText,
                PropertyValue::RichText(vec![RichText::text(format!("value {index}"))]),
            ),
        );
    }
    nested.add_page(page).unwrap();
    let nested_store = CrdtStore::new();
    let (nested_state, _) = measured("crdt_nested_property_sync", || {
        nested_store.sync(&nested, "nested", None).unwrap()
    });
    nested.page_mut("nested").unwrap().title = "Nested replacement".into();
    measured("crdt_nested_property_reseed", || {
        nested_store.reseed_page(&nested, "nested").unwrap();
    });
    println!("crdt_nested_property_state_bytes={}", nested_state.len());

    // Deleted document history remains part of the encoded generation.
    let before_delete = store.sync(&workspace, &page_id, None).unwrap().0.len();
    {
        let page = workspace.page_mut(&page_id).unwrap();
        page.blocks.truncate(5);
    }
    store.reseed_page(&workspace, &page_id).unwrap();
    let after_delete = store.sync(&workspace, &page_id, None).unwrap().0.len();
    println!(
        "crdt_deleted_history state_before_delete={before_delete} state_after_delete={after_delete}"
    );
}

#[test]
fn perf_crdt_generation_reconstruction_matrix() {
    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        println!("CRDT generation benchmark skipped; set ION_OF_NOTES_PERF=1 to run");
        return;
    }
    use ion_of_notes::server::CrdtStore;

    fn measured<T>(label: &str, run: impl FnOnce() -> T) -> T {
        let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
        let started = Instant::now();
        let value = run();
        let elapsed = started.elapsed();
        let bytes = ALLOCATED_BYTES.load(Ordering::Relaxed) - allocated;
        println!(
            "{label}: {:.1} ms, {} allocated bytes",
            elapsed.as_secs_f64() * 1000.0,
            bytes
        );
        value
    }

    // Small collaborative page.
    let mut workspace = workspace_with_blocks(1, 10);
    let page_id = "page-0".to_string();
    {
        let store = CrdtStore::new();
        store.ensure_page(&workspace, &page_id).unwrap();
        workspace.page_mut(&page_id).unwrap().title = "Small replacement".into();
        workspace.page_mut(&page_id).unwrap().blocks[0].text = "Updated body".into();
        measured("crdt generation small page", || {
            store.reseed_page(&workspace, &page_id).unwrap();
        });
    }

    // 5,000-block page.
    let mut workspace = workspace_with_blocks(1, 5_000);
    {
        let store = CrdtStore::new();
        store.ensure_page(&workspace, &page_id).unwrap();
        workspace.page_mut(&page_id).unwrap().title = "Large page replacement".into();
        workspace.page_mut(&page_id).unwrap().blocks[0].text = "Updated large body".into();
        measured("crdt generation 5000-block page", || {
            store.reseed_page(&workspace, &page_id).unwrap();
        });
    }

    // Large database page (rows map collection and sorting).
    let mut workspace = Workspace::seed("crdt-generation-database");
    workspace.ensure_data_sources();
    let database_page = "p-tasks".to_string();
    let data_source_id = {
        let data_source = workspace
            .data_sources
            .iter_mut()
            .find(|data_source| data_source.id == "ds-p-tasks")
            .expect("seeded tasks data source");
        for index in 0..1_000 {
            let mut row = Page::new(format!("row-perf-{index}"), format!("Row {index}"), "");
            row.data_source_id = Some(data_source.id.clone());
            row.blocks.clear();
            data_source.rows.push(row);
        }
        data_source.id.clone()
    };
    assert!(!data_source_id.is_empty());
    {
        let store = CrdtStore::new();
        store.ensure_page(&workspace, &database_page).unwrap();
        workspace.page_mut(&database_page).unwrap().title = "Database replacement".into();
        measured("crdt generation large database page", || {
            store.reseed_page(&workspace, &database_page).unwrap();
        });
    }

    // 100 initialized documents on a whole-workspace replacement.
    let mut workspace = workspace_with_blocks(100, 5);
    {
        let store = CrdtStore::new();
        for index in 0..100 {
            store
                .ensure_page(&workspace, &format!("page-{index}"))
                .unwrap();
        }
        for index in 0..100 {
            workspace.page_mut(&format!("page-{index}")).unwrap().title =
                format!("Workspace replacement {index}");
        }
        measured("crdt generation 100 initialized documents", || {
            store.reseed_all(&workspace).unwrap();
        });
    }

    // Reset recovery reconstruction over initialized documents.
    {
        let store = CrdtStore::new();
        for index in 0..100 {
            store
                .ensure_page(&workspace, &format!("page-{index}"))
                .unwrap();
        }
        measured("crdt reset recovery reconstruction (100 documents)", || {
            store.reseed_all(&workspace).unwrap();
        });
    }

    // Repeated authoritative replacements: latency and allocation growth.
    let mut workspace = workspace_with_blocks(1, 20);
    let store = CrdtStore::new();
    store.ensure_page(&workspace, &page_id).unwrap();
    let mut allocations = Vec::new();
    let mut latencies = Vec::new();
    for revision in 0..10 {
        workspace.page_mut(&page_id).unwrap().title = format!("Repeated {revision}");
        let allocated = ALLOCATED_BYTES.load(Ordering::Relaxed);
        let started = Instant::now();
        store.reseed_page(&workspace, &page_id).unwrap();
        latencies.push(started.elapsed());
        allocations.push(ALLOCATED_BYTES.load(Ordering::Relaxed) - allocated);
    }
    latencies.sort_unstable();
    println!(
        "crdt generation repeated replacements: p50 {:.1} ms, first alloc {}, last alloc {}",
        latencies[latencies.len() / 2].as_secs_f64() * 1000.0,
        allocations.first().copied().unwrap_or(0),
        allocations.last().copied().unwrap_or(0)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn perf_media_range_reads_matrix() {
    use axum::body::{Body, to_bytes};
    use axum::http::Request as HttpRequest;
    use ion_of_notes::cluster::{ContentStore, InMemoryContentStore};
    use ion_of_notes::server::web::router;
    use ion_of_notes::server::{API_VERSION, ApiRequest, Method, OWNER_TOKEN, RequestTransport};
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use tower::ServiceExt;

    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        println!("media range benchmark skipped; set ION_OF_NOTES_PERF=1 to run");
        return;
    }

    #[derive(Clone)]
    struct CountingRangeStore {
        inner: InMemoryContentStore,
        range_bytes: Arc<AtomicUsize>,
        full_reads: Arc<AtomicUsize>,
        full_bytes: Arc<AtomicUsize>,
    }

    impl ContentStore for CountingRangeStore {
        fn put(&self, workspace_id: &str, upload_id: &str, bytes: &[u8]) -> std::io::Result<()> {
            self.inner.put(workspace_id, upload_id, bytes)
        }
        fn get(&self, workspace_id: &str, upload_id: &str) -> std::io::Result<Option<Vec<u8>>> {
            let bytes = self.inner.get(workspace_id, upload_id)?;
            if let Some(bytes) = &bytes {
                self.full_reads.fetch_add(1, Ordering::SeqCst);
                self.full_bytes.fetch_add(bytes.len(), Ordering::SeqCst);
            }
            Ok(bytes)
        }
        fn len(&self, workspace_id: &str, upload_id: &str) -> std::io::Result<Option<u64>> {
            self.inner.len(workspace_id, upload_id)
        }
        fn delete(&self, workspace_id: &str, upload_id: &str) -> std::io::Result<()> {
            self.inner.delete(workspace_id, upload_id)
        }
        fn list(&self, workspace_id: &str) -> std::io::Result<Vec<String>> {
            self.inner.list(workspace_id)
        }
        fn read_range(
            &self,
            workspace_id: &str,
            upload_id: &str,
            offset: u64,
            len: usize,
        ) -> std::io::Result<Option<Vec<u8>>> {
            let bytes = self
                .inner
                .read_range(workspace_id, upload_id, offset, len)?;
            if let Some(bytes) = &bytes {
                self.range_bytes.fetch_add(bytes.len(), Ordering::SeqCst);
            }
            Ok(bytes)
        }
    }

    let range_bytes = Arc::new(AtomicUsize::new(0));
    let full_reads = Arc::new(AtomicUsize::new(0));
    let full_bytes = Arc::new(AtomicUsize::new(0));
    let store = CountingRangeStore {
        inner: InMemoryContentStore::default(),
        range_bytes: Arc::clone(&range_bytes),
        full_reads: Arc::clone(&full_reads),
        full_bytes: Arc::clone(&full_bytes),
    };
    let mut server = WorkspaceServer::new(Workspace::seed("media-range-bench"));
    let workspace_id = server.workspace.settings.id.clone();
    server.use_content_store(Arc::new(store.clone()));
    let mut upload = ApiRequest::new(Method::Post, "/api/v2/media/video?page_id=p-home", None)
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", format!("Bearer {OWNER_TOKEN}"));
    upload.body_bytes = Some(b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2".to_vec());
    let uploaded = server.handle(&upload);
    assert_eq!(uploaded.status, 201, "{}", uploaded.body);
    let data: serde_json::Value = serde_json::from_str(&uploaded.body).unwrap();
    let id = data["data"]["id"].as_str().expect("video id").to_string();
    let total = 50 * 1024 * 1024usize;
    let large: Vec<u8> = (0..total).map(|index| (index % 251) as u8).collect();
    store.inner.put(&workspace_id, &id, &large).unwrap();
    let app = router(server);

    for size in [64 * 1024usize, 1024 * 1024, 5 * 1024 * 1024, total] {
        const SAMPLES: usize = 3;
        let mut latency = Vec::with_capacity(SAMPLES);
        let mut allocated = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            range_bytes.store(0, Ordering::SeqCst);
            full_reads.store(0, Ordering::SeqCst);
            full_bytes.store(0, Ordering::SeqCst);
            let request = HttpRequest::builder()
                .method("GET")
                .uri(format!("/api/v2/media/blob/{id}"))
                .header("authorization", format!("Bearer {OWNER_TOKEN}"))
                .header("range", format!("bytes=0-{}", size - 1))
                .body(Body::empty())
                .unwrap();
            let before = ALLOCATED_BYTES.load(Ordering::Relaxed);
            let started = Instant::now();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), axum::http::StatusCode::PARTIAL_CONTENT);
            let body = to_bytes(response.into_body(), size + 1024).await.unwrap();
            latency.push(started.elapsed());
            allocated.push(ALLOCATED_BYTES.load(Ordering::Relaxed) - before);
            assert_eq!(body.len(), size);
            assert_eq!(range_bytes.load(Ordering::SeqCst), size);
            assert_eq!(
                full_reads.load(Ordering::SeqCst),
                0,
                "range path must not materialize the full object"
            );
            assert_eq!(full_bytes.load(Ordering::SeqCst), 0);
        }
        latency.sort_unstable();
        allocated.sort_unstable();
        println!(
            "media range {size} bytes: p50 {:.2} ms, p95 allocated bytes {} request bytes {}",
            latency[SAMPLES / 2].as_secs_f64() * 1000.0,
            allocated[SAMPLES - 1],
            size
        );
    }
    println!("media range backing object size: {total} bytes");
}

#[test]
fn perf_harness_reports_load_search_and_crdt() {
    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        println!("perf harness skipped; set ION_OF_NOTES_PERF=1 to run");
        return;
    }

    measure_snapshot_publication();
    measure(10, 100);
    measure(100, 100);
    measure(500, 100);
    for blocks in [100, 5_000, 50_000] {
        measure_page_mutations(blocks);
    }
    measure_retained_snapshots();
    measure_history_retention();
}

/// Snapshot publication cost by workspace size and collaboration history
/// (spec-372). Run with `ION_OF_NOTES_PERF=1`.
fn measure_snapshot_publication() {
    const SAMPLES: usize = 25;
    for (pages, history_versions) in [(100, 0), (1000, 0), (1000, 50)] {
        let workspace = workspace_with_blocks(pages, 10);
        let mut server = WorkspaceServer::new(workspace.clone());
        if history_versions > 0 {
            for index in 0..history_versions {
                let mut revision = workspace.pages[0].clone();
                revision.title = format!("Revision {index}");
                server.collab.record_version(&revision, "m-owner");
            }
        }
        server.enable_read_snapshots();
        let mut latency = Vec::with_capacity(SAMPLES);
        let mut requested = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            server.workspace.version = server.workspace.version.wrapping_add(1);
            if history_versions > 0 {
                server.collab.version = server.collab.version.wrapping_add(1);
            }
            let before = ALLOCATED_BYTES.load(Ordering::Relaxed);
            let started = Instant::now();
            server.publish_snapshot();
            latency.push(started.elapsed());
            requested.push(ALLOCATED_BYTES.load(Ordering::Relaxed) - before);
        }
        latency.sort_unstable();
        requested.sort_unstable();
        let micros = |index: usize| latency[index].as_secs_f64() * 1_000_000.0;
        println!(
            "snapshot publication pages={pages} history={history_versions}: p50 {:.1} us, p95 {:.1} us, p95 {} allocated bytes",
            micros(SAMPLES / 2),
            micros((SAMPLES * 95 / 100).min(SAMPLES - 1)),
            requested[(SAMPLES * 95 / 100).min(SAMPLES - 1)]
        );
    }
}

/// Count bytes requested from the system allocator in this benchmark binary.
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
// System. The counters only observe successful allocations and releases.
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

fn measure_mutation<T, R>(
    label: &str,
    mut prepare: impl FnMut() -> T,
    mut mutate: impl FnMut(&mut T, usize) -> R,
) {
    const SAMPLES: usize = 40;
    black_box(mutate(&mut prepare(), SAMPLES));
    let mut latency = [Duration::ZERO; SAMPLES];
    let mut requested = [0; SAMPLES];
    for index in 0..SAMPLES {
        let mut edit = prepare();
        let previous_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
        let start = Instant::now();
        let result = black_box(mutate(&mut edit, index));
        latency[index] = start.elapsed();
        requested[index] = ALLOCATED_BYTES.load(Ordering::Relaxed) - previous_bytes;
        drop(result);
        black_box(edit);
    }
    latency.sort_unstable();
    requested.sort_unstable();
    let micros = |index: usize| latency[index].as_secs_f64() * 1_000_000.0;
    println!(
        "{label}: p50 {:.1} us, p95 {:.1} us, p99 {:.1} us, p95 {} allocated bytes",
        micros(19),
        micros(37),
        micros(39),
        requested[37]
    );
}

fn change_body(workspace: &mut Workspace, index: usize) {
    workspace.page_mut("page-0").unwrap().blocks[0].apply_plain_text(if index.is_multiple_of(2) {
        "one edit"
    } else {
        "two edits"
    });
}

fn measure_page_mutations(blocks: usize) {
    println!("--- single page / {blocks} blocks ---");
    let original = workspace_with_blocks(1, blocks);
    measure_mutation("snapshot clone", || (), |_, _| original.clone());
    measure_mutation("first text write", || original.clone(), change_body);

    let mut editing = original.clone();
    change_body(&mut editing, 1);
    measure_mutation(
        "steady text write",
        || (),
        |_, index| change_body(&mut editing, index),
    );
    assert_eq!(
        original.pages[0].blocks[0].text,
        "page 0 block 0 searchable token0"
    );
}

fn measure_retained_snapshots() {
    const REVISIONS: usize = 32;
    let original = workspace_with_blocks(1, 5_000);
    let measure = |label, make_snapshot: &dyn Fn(usize) -> Workspace| {
        let before = LIVE_BYTES.load(Ordering::Relaxed);
        let retained: Vec<_> = (0..REVISIONS).map(make_snapshot).collect();
        let added = LIVE_BYTES.load(Ordering::Relaxed).saturating_sub(before);
        println!("{label}: {added} additional requested bytes retained");
        black_box(retained)
    };
    let unchanged = measure("32 unchanged snapshots", &|_| original.clone());
    let edited = measure("32 edited snapshots", &|index| {
        let mut workspace = original.clone();
        change_body(&mut workspace, index);
        workspace
    });
    assert_eq!(
        unchanged[0].pages[0].blocks[0].text,
        "page 0 block 0 searchable token0"
    );
    assert_eq!(edited[REVISIONS - 1].pages[0].blocks[0].text, "two edits");

    let mut history = CollabState::new();
    measure_mutation(
        "history append",
        || (),
        |_, _| history.record_version(&original.pages[0], "m-owner"),
    );
}

fn measure_history_retention() {
    const REVISIONS: usize = 32;
    let original = workspace_with_blocks(1, 5_000);
    let mut history = CollabState::new();
    let baseline = LIVE_BYTES.load(Ordering::Relaxed);
    for index in 0..REVISIONS {
        let mut workspace = original.clone();
        workspace.page_mut("page-0").unwrap().blocks[0]
            .apply_plain_text(format!("distinct revision {index}"));
        history.record_version(&workspace.pages[0], "m-owner");
    }
    let retained = LIVE_BYTES.load(Ordering::Relaxed).saturating_sub(baseline);
    println!("{REVISIONS} history revisions: {retained} additional requested bytes retained");
    assert_eq!(history.versions.len(), REVISIONS);

    let live = timed("latest live snapshot restoration", || {
        history
            .versions
            .last()
            .unwrap()
            .snapshot
            .restore_page()
            .unwrap()
    });
    assert_eq!(live.blocks[0].text, "distinct revision 31");
    let encoded = timed("full history encoding", || {
        serde_json::to_vec(&history).unwrap()
    });
    let materialized = LIVE_BYTES
        .load(Ordering::Relaxed)
        .saturating_sub(baseline)
        .saturating_sub(encoded.capacity());
    println!("history after encoding: {materialized} additional requested bytes retained");
    let warm = timed("cached history encoding", || {
        serde_json::to_vec(&history).unwrap()
    });
    assert_eq!(encoded, warm);
    drop(warm);
    let restored: CollabState = timed("full history decoding", || {
        serde_json::from_slice(&encoded).unwrap()
    });
    println!("encoded history: {} bytes", encoded.len());
    let latest = timed("latest stored snapshot restoration", || {
        restored
            .versions
            .last()
            .unwrap()
            .snapshot
            .restore_page()
            .unwrap()
    });
    assert_eq!(latest, live);
}

fn history_with_revisions(blocks: usize, revisions: usize) -> CollabState {
    let original = workspace_with_blocks(1, blocks);
    let mut history = CollabState::new();
    for index in 0..revisions {
        let mut workspace = original.clone();
        workspace.page_mut("page-0").unwrap().blocks[0]
            .apply_plain_text(format!("distinct revision {index}"));
        history.record_version(&workspace.pages[0], "m-owner");
    }
    history
}

fn measure_history_save_path() {
    const BLOCKS: usize = 5_000;
    const REVISIONS: usize = 32;
    let history = history_with_revisions(BLOCKS, REVISIONS);
    let baseline = LIVE_BYTES.load(Ordering::Relaxed);
    println!("--- history save path: {REVISIONS} revisions of {BLOCKS} blocks ---");
    let workspace = workspace_with_blocks(1, BLOCKS);
    let json_workspace = common::temp_path("perf-history-workspace", "json");
    let json_collab = common::temp_path("perf-history-collab", "json");
    let json_server = WorkspaceServer::with_stores(
        workspace.clone(),
        history.clone(),
        JsonStore::new(&json_workspace),
        JsonCollabStore::new(&json_collab),
    );
    timed("JSON save path cold history persist", || {
        json_server.persist().unwrap()
    });
    let retained = LIVE_BYTES.load(Ordering::Relaxed).saturating_sub(baseline);
    println!("retained after first history encoding: {retained} requested bytes");
    let collab_bytes = std::fs::metadata(&json_collab)
        .map(|meta| meta.len())
        .unwrap_or(0);
    println!("JSON collab document: {collab_bytes} bytes");
    let cold_archive = serde_json::to_vec_pretty(&history).unwrap();
    assert_eq!(cold_archive.len() as u64, collab_bytes);
    timed("JSON save path warm history persist", || {
        json_server.persist().unwrap()
    });
    let loaded = JsonCollabStore::new(&json_collab).load().unwrap().unwrap();
    assert_eq!(loaded.versions.len(), REVISIONS);
    assert_eq!(
        loaded
            .versions
            .last()
            .unwrap()
            .snapshot
            .restore_page()
            .unwrap()
            .blocks[0]
            .text,
        "distinct revision 31"
    );
    drop(json_server);
    common::remove(&json_workspace);
    common::remove(&json_collab);

    let sqlite_path = common::temp_path("perf-history", "sqlite3");
    let store = SqliteStore::open(&sqlite_path).unwrap();
    let sqlite_history = history_with_revisions(BLOCKS, REVISIONS);
    let mut sqlite_server =
        WorkspaceServer::with_stores(workspace, sqlite_history, store.clone(), store.clone());
    sqlite_server.use_snapshot_store(store.clone());
    timed("SQLite save path cold history persist", || {
        sqlite_server.persist().unwrap()
    });
    let database_bytes = std::fs::metadata(&sqlite_path)
        .map(|meta| meta.len())
        .unwrap_or(0);
    println!("SQLite database: {database_bytes} bytes");
    timed("SQLite save path warm history persist", || {
        sqlite_server.persist().unwrap()
    });
    let loaded = timed("SQLite history load", || {
        store.load_collab().unwrap().unwrap()
    });
    assert_eq!(loaded.versions.len(), REVISIONS);
    assert_eq!(
        loaded
            .versions
            .last()
            .unwrap()
            .snapshot
            .restore_page()
            .unwrap()
            .blocks[0]
            .text,
        "distinct revision 31"
    );
    drop(sqlite_server);
    drop(store);
    common::remove(&sqlite_path);
    common::remove(&sqlite_path.with_extension("sqlite3-wal"));
    common::remove(&sqlite_path.with_extension("sqlite3-shm"));
}

#[test]
fn perf_history_persistence_save_path() {
    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        return;
    }
    measure_history_save_path();
}

const COLLAB_EDITS: usize = 16;
const COLLAB_READS: usize = 36;

#[test]
fn perf_sqlite_history_save_scaling() {
    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        return;
    }
    for pages in [1, 10, 50, 100] {
        let (mut workspace, mut collab) = history_scaling_fixture(pages);
        let path = common::temp_path("perf-history-scaling", "sqlite3");
        common::remove(&path);
        let store = SqliteStore::open(&path).unwrap();
        store.persist_snapshots(&workspace, &collab).unwrap();
        let mut samples =
            measure_history_edits(&mut workspace, &mut collab, |workspace, collab| {
                store.persist_page(workspace, collab, "page-0").unwrap();
            });
        measure_requests(
            &format!("SQLite with {} retained revisions", collab.versions.len()),
            &mut samples,
        );
        assert_eq!(collab.versions.len(), pages * 50);
        drop(store);
        let reopened = SqliteStore::open(&path).unwrap();
        assert_eq!(reopened.load_workspace().unwrap().unwrap(), workspace);
        assert_eq!(reopened.load_collab().unwrap().unwrap(), collab);
        drop(reopened);
        common::remove(&path);
    }
}

#[test]
fn perf_json_history_save_scaling() {
    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        return;
    }
    for pages in [1, 10, 50, 100] {
        let (mut workspace, mut collab) = history_scaling_fixture(pages);
        let workspace_path = common::temp_path("perf-json-scaling-workspace", "json");
        let collab_path = common::temp_path("perf-json-scaling-collab", "json");
        common::remove(&workspace_path);
        common::remove(&collab_path);
        let workspace_store = JsonStore::new(&workspace_path);
        let collab_store = JsonCollabStore::new(&collab_path);
        workspace_store.persist(&workspace).unwrap();
        collab_store.persist(&collab).unwrap();
        let mut samples =
            measure_history_edits(&mut workspace, &mut collab, |workspace, collab| {
                workspace_store.persist(workspace).unwrap();
                collab_store.persist(collab).unwrap();
            });
        measure_requests(
            &format!("JSON with {} retained revisions", collab.versions.len()),
            &mut samples,
        );
        assert_eq!(collab.versions.len(), pages * 50);
        assert_eq!(
            JsonStore::new(&workspace_path).load().unwrap().unwrap(),
            workspace
        );
        assert_eq!(
            JsonCollabStore::new(&collab_path).load().unwrap().unwrap(),
            collab
        );
        common::remove(&workspace_path);
        common::remove(&collab_path);
    }
}

fn history_scaling_fixture(pages: usize) -> (Workspace, CollabState) {
    let workspace = workspace_with_blocks(pages, 16);
    let mut collab = CollabState::new();
    for page in &workspace.pages {
        let mut revision = page.clone();
        for index in 0..50 {
            revision.blocks[0].apply_plain_text(format!("Revision {index}"));
            collab.record_version(&revision, "m-owner");
        }
    }
    (workspace, collab)
}

fn measure_history_edits(
    workspace: &mut Workspace,
    collab: &mut CollabState,
    mut persist: impl FnMut(&Workspace, &CollabState),
) -> [Duration; 20] {
    std::array::from_fn(|index| {
        let page = workspace.page_mut("page-0").unwrap();
        page.blocks[0].apply_plain_text(format!("Edit {index}"));
        collab.record_version(page, "m-owner");
        let start = Instant::now();
        persist(workspace, collab);
        start.elapsed()
    })
}

fn measure_requests(label: &str, samples: &mut [Duration]) {
    samples.sort_unstable();
    let percentile =
        |rank: usize| samples[(samples.len() * rank).div_ceil(100) - 1].as_secs_f64() * 1_000.0;
    println!(
        "{label} ({} requests): p50 {:.2} ms, p95 {:.2} ms, p99 {:.2} ms",
        samples.len(),
        percentile(50),
        percentile(95),
        percentile(99),
    );
}

type PerfRemoteClient = ion_of_notes::client::Client<ion_of_notes::remote::RemoteRest>;

fn loopback_client(base: &str) -> PerfRemoteClient {
    use ion_of_notes::remote::RemoteRest;
    use ion_of_notes::server::OWNER_TOKEN;

    PerfRemoteClient::with_token(RemoteRest::connect(base, OWNER_TOKEN), OWNER_TOKEN)
}

fn collab_editor(base: &str, editor: usize, start: &std::sync::Barrier) -> Vec<Duration> {
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, ReadTxn, Text, Transact, Update};

    let mut client = loopback_client(base);
    start.wait();
    let (initial, _) = client.crdt_sync("page-0", None).unwrap();
    let doc = Doc::with_client_id(editor as u64 + 1);
    doc.transact_mut()
        .apply_update(Update::decode_v1(&initial).unwrap())
        .unwrap();
    let text = doc.get_or_insert_text("block:page-0-b0");
    (0..COLLAB_EDITS)
        .map(|edit| {
            let update = {
                let mut transaction = doc.transact_mut();
                let before = transaction.state_vector();
                text.insert(&mut transaction, 0, &format!("[{editor}:{edit}] "));
                transaction.encode_diff_v1(&before)
            };
            let started = Instant::now();
            client
                .apply_crdt_update("page-0", &update, "m-owner")
                .unwrap();
            started.elapsed()
        })
        .collect()
}

fn collab_reader(base: &str, start: &std::sync::Barrier) -> [Vec<Duration>; 3] {
    let mut client = loopback_client(base);
    let mut samples: [Vec<Duration>; 3] = Default::default();
    start.wait();
    for read in 0..COLLAB_READS {
        let kind = read % samples.len();
        let started = Instant::now();
        match kind {
            0 => {
                assert_eq!(client.get_page("page-0").unwrap().blocks.len(), 200);
            }
            1 => {
                assert_eq!(client.list_pages().unwrap().len(), 50);
            }
            _ => {
                assert_eq!(client.page_versions("page-1").unwrap().len(), 8);
            }
        }
        samples[kind].push(started.elapsed());
    }
    samples
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn perf_collaborative_editing_through_http_and_sqlite() {
    use ion_of_notes::server::web::router;
    use ion_of_notes::store::SqliteStore;
    use std::sync::{Arc, Barrier};

    if std::env::var("ION_OF_NOTES_PERF").ok().as_deref() != Some("1") {
        return;
    }

    let path = common::temp_path("perf-collaboration", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    let workspace = workspace_with_blocks(50, 200);
    let mut collab = CollabState::new();
    for revision in 0..8 {
        let mut page = workspace.page("page-1").unwrap().clone();
        page.blocks[0].apply_plain_text(format!("prior revision {revision}"));
        collab.record_version(&page, "m-owner");
    }
    let mut server = WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    server.configure_rate_limits(1_000, 1_000, Duration::from_secs(60));
    server.persist().unwrap();

    let (base, server) = common::start_loopback(router(server)).await;
    let start = Arc::new(Barrier::new(4));
    let edits = (0..2)
        .map(|editor| {
            let (base, start) = (base.clone(), Arc::clone(&start));
            tokio::task::spawn_blocking(move || collab_editor(&base, editor, &start))
        })
        .collect::<Vec<_>>();
    let reads = (0..2)
        .map(|_| {
            let (base, start) = (base.clone(), Arc::clone(&start));
            tokio::task::spawn_blocking(move || collab_reader(&base, &start))
        })
        .collect::<Vec<_>>();

    let mut written = Vec::new();
    for worker in edits {
        written.extend(worker.await.unwrap());
    }
    let mut read: [Vec<Duration>; 3] = Default::default();
    for worker in reads {
        for (all, samples) in read.iter_mut().zip(worker.await.unwrap()) {
            all.extend(samples);
        }
    }
    measure_requests("concurrent CRDT edit", &mut written);
    for (label, samples) in ["read page", "list pages", "read history"]
        .into_iter()
        .zip(&mut read)
    {
        measure_requests(label, samples);
    }

    let observed =
        tokio::task::spawn_blocking(move || loopback_client(&base).get_page("page-0").unwrap())
            .await
            .unwrap();
    server.abort();
    let _ = server.await;
    let store = SqliteStore::open(&path).unwrap();
    let reopened = store.load_workspace().unwrap().unwrap();
    let text = &observed.blocks[0].text;
    for editor in 0..2 {
        for edit in 0..COLLAB_EDITS {
            assert!(text.contains(&format!("[{editor}:{edit}]")));
        }
    }
    assert_eq!(&reopened.page("page-0").unwrap().blocks[0].text, text);
    drop(store);
    common::remove(&path);
}
