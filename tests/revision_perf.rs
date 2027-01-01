//! Opt-in revision, snapshot receipt and remote-edit traffic benchmark
//! (spec 0772).
//!
//! ```text
//! ION_OF_NOTES_PERF=1 cargo test --no-default-features --test revision_perf -- --nocapture
//! ```
//! Optional: `ION_OF_NOTES_REVISION_PERF_SCENARIOS=100,1000,10000`.

mod common;

use ion_of_notes::cluster::ClusterMutationIdentity;
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
use ion_of_notes::remote::RemoteRest;
use ion_of_notes::server::web::router;
use ion_of_notes::server::{
    API_VERSION, ApiRequest, Method, Plan, RequestTransport, WorkspaceServer,
};
use ion_of_notes::store::{SnapshotStore, SqliteStore, StoredIdempotentResponse};
use std::time::{Duration, Instant};

fn enabled() -> bool {
    std::env::var("ION_OF_NOTES_PERF").ok().as_deref() == Some("1")
}

fn scenarios() -> Vec<usize> {
    std::env::var("ION_OF_NOTES_REVISION_PERF_SCENARIOS")
        .ok()
        .map(|value| {
            value
                .split(',')
                .filter_map(|item| item.trim().parse::<usize>().ok())
                .collect()
        })
        .filter(|items: &Vec<usize>| !items.is_empty())
        .unwrap_or_else(|| vec![100, 1000, 10000])
}

fn workspace_with_pages(pages: usize) -> Workspace {
    let mut workspace = Workspace::new("revision-perf");
    let pages: Vec<Page> = (0..pages)
        .map(|index| {
            let id = format!("page-{index}");
            let mut page = Page::new(&id, format!("Page {index}"), "");
            page.blocks = vec![Block::new(
                format!("{id}-b0"),
                BlockKind::Paragraph,
                format!("benchmark body for page {index}"),
            )];
            page
        })
        .collect();
    workspace.replace_pages(pages);
    workspace.ensure_data_sources();
    workspace.ensure_views();
    workspace.bump_version();
    workspace
}

fn percentile(samples: &mut [Duration], percent: usize) -> f64 {
    samples.sort_unstable();
    let index = (samples.len() - 1) * percent / 100;
    samples[index].as_secs_f64() * 1000.0
}

#[test]
fn snapshot_revision_and_receipt_matrix() {
    if !enabled() {
        return;
    }
    for pages in scenarios() {
        let workspace = workspace_with_pages(pages);
        assert_eq!(
            workspace.compute_revision_digest(),
            workspace.revision_digest,
            "benchmark fixture must carry coherent revision metadata"
        );
        assert_eq!(workspace.revision_digest.len(), 64);
        let encoded = serde_json::to_vec(&workspace).unwrap();
        let mut digest_samples = Vec::new();
        let mut fingerprint_samples = Vec::new();
        let mut receipts = std::collections::BTreeMap::new();
        for operation in 0..20 {
            let start = Instant::now();
            let digest = workspace.compute_revision_digest();
            digest_samples.push(start.elapsed());
            let start = Instant::now();
            let fingerprint = ClusterMutationIdentity::fingerprint(
                "workspace-snapshot",
                &workspace.settings.id,
                &encoded,
            );
            fingerprint_samples.push(start.elapsed());
            receipts.insert(format!("op-{operation}"), (fingerprint, digest));
        }
        assert_eq!(receipts.len(), 20);
        println!(
            "snapshot matrix pages={pages} workspace_bytes={} digest_p50_ms={:.2} digest_p95_ms={:.2} fingerprint_p50_ms={:.2} fingerprint_p95_ms={:.2}",
            encoded.len(),
            percentile(&mut digest_samples, 50),
            percentile(&mut digest_samples, 95),
            percentile(&mut fingerprint_samples, 50),
            percentile(&mut fingerprint_samples, 95),
        );
    }
}

#[test]
fn remote_edit_traffic_by_workspace_size() {
    if !enabled() {
        return;
    }
    let targets = std::env::var("ION_OF_NOTES_REVISION_PERF_TRAFFIC_BYTES")
        .ok()
        .map(|value| {
            value
                .split(',')
                .filter_map(|item| item.trim().parse::<usize>().ok())
                .collect::<Vec<_>>()
        })
        .filter(|items| !items.is_empty())
        .unwrap_or_else(|| vec![10 * 1024, 1024 * 1024, 10 * 1024 * 1024]);
    for target_bytes in targets {
        let sample = workspace_with_pages(16);
        let sample_bytes = serde_json::to_vec(&sample).unwrap().len().max(1);
        let pages = (target_bytes.div_ceil(sample_bytes) * 16).max(1);
        let workspace = workspace_with_pages(pages);
        let page_count = workspace.pages.len();
        let workspace_bytes = serde_json::to_vec(&workspace).unwrap().len();
        let mut page = workspace.page("page-0").unwrap().clone();
        page.title = "Remote traffic edit".into();
        let patch_body = serde_json::to_string(&page).unwrap();
        let patch_request = ApiRequest::new(
            Method::Patch,
            "/api/v2/pages/page-0",
            Some(patch_body.clone()),
        )
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", "Bearer owner-token")
        .with_header("Idempotency-Key", "11111111-1111-4111-8111-111111111111");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let mut server = WorkspaceServer::new(workspace);
        server.set_plan(Plan::Business);
        let (base, handle) = runtime.block_on(common::start_loopback(router(server)));
        let mut rest = RemoteRest::connect(&base, "owner-token");
        let start = Instant::now();
        let patch_response = rest.handle(&patch_request);
        let patch_elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        assert!(
            (200..300).contains(&patch_response.status),
            "remote PATCH failed: {}",
            patch_response.body
        );
        let confirmation_request = ApiRequest::new(Method::Get, "/api/v2/workspace", None)
            .with_header("ion-of-notes-version", API_VERSION)
            .with_header("authorization", "Bearer owner-token");
        let start = Instant::now();
        let confirmation = rest.handle(&confirmation_request);
        let confirmation_elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(confirmation.status, 200, "{}", confirmation.body);
        println!(
            "remote traffic target_bytes={target_bytes} pages={page_count} workspace_bytes={workspace_bytes} patch_request_bytes={} patch_response_bytes={} confirmation_response_bytes={} patch_ms={:.2} confirmation_ms={:.2}",
            patch_body.len(),
            patch_response.body.len(),
            confirmation.body.len(),
            patch_elapsed_ms,
            confirmation_elapsed_ms
        );
        handle.abort();
        drop(rest);
        runtime.shutdown_timeout(std::time::Duration::from_secs(1));
    }
}

#[test]
fn snapshot_receipt_count_matrix() {
    if !enabled() {
        return;
    }
    let directory = common::temp_dir("revision-receipt-perf");
    for receipts in [10usize, 100, 1000] {
        let db = directory.join(format!("receipts-{receipts}.sqlite"));
        let store = SqliteStore::open(&db).expect("receipt store");
        let workspace = workspace_with_pages(1);
        let collab = CollabState::new();
        store
            .persist_snapshots(&workspace, &collab)
            .expect("seed receipt store");
        let payload = serde_json::to_vec(&workspace).unwrap();
        let start = Instant::now();
        let mut payload_bytes = 0usize;
        let mut last_key = String::new();
        for index in 0..receipts {
            let key = format!("00000000-0000-4000-8000-{index:012}");
            let fingerprint = ClusterMutationIdentity::fingerprint(
                "workspace-snapshot",
                &workspace.settings.id,
                &payload,
            );
            let response = StoredIdempotentResponse {
                fingerprint,
                status: 200,
                body: format!(
                    "{{\"data\":{{\"operation\":{index},\"workspace_revision\":{}}},\"error\":null}}",
                    workspace.version
                ),
                created_at: 1,
            };
            payload_bytes += key.len() + serde_json::to_vec(&response).unwrap().len();
            store
                .store_idempotent_response(&workspace.settings.id, "m-owner", &key, &response)
                .expect("store real receipt");
            last_key = key;
        }
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        let loaded = store
            .load_idempotent_response(&workspace.settings.id, "m-owner", &last_key)
            .expect("load stored receipt")
            .expect("receipt persisted");
        assert_eq!(loaded.status, 200);
        let stored_bytes = payload_bytes;
        println!(
            "receipt matrix receipts={receipts} elapsed_ms={elapsed_ms:.2} bytes={stored_bytes} store=sqlite"
        );
        drop(store);
        let _ = std::fs::remove_file(&db);
    }
    let _ = std::fs::remove_dir_all(directory);
}
