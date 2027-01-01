//! Opt-in revision, snapshot receipt and remote-edit traffic benchmark
//! (spec 0772).
//!
//! ```text
//! ION_OF_NOTES_PERF=1 cargo test --no-default-features --test revision_perf -- --nocapture
//! ```
//! Optional: `ION_OF_NOTES_REVISION_PERF_SCENARIOS=100,1000,10000`.

use ion_of_notes::cluster::ClusterMutationIdentity;
use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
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
    for index in 0..pages {
        let id = format!("page-{index}");
        let mut page = Page::new(&id, format!("Page {index}"), "");
        page.blocks = vec![Block::new(
            format!("{id}-b0"),
            BlockKind::Paragraph,
            format!("benchmark body for page {index}"),
        )];
        workspace.add_page(page).unwrap();
    }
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
    for target_bytes in [10 * 1024usize, 1024 * 1024, 10 * 1024 * 1024] {
        let sample = workspace_with_pages(16);
        let sample_bytes = serde_json::to_vec(&sample).unwrap().len().max(1);
        let pages = (target_bytes.div_ceil(sample_bytes) * 16).max(1);
        let workspace = workspace_with_pages(pages);
        let workspace_bytes = serde_json::to_vec(&workspace).unwrap().len();
        let page = workspace.page("page-0").unwrap().clone();
        let page_bytes = serde_json::to_vec(&page).unwrap().len();
        let revision_bytes = format!(
            "{{\"workspace_revision\":1,\"revision_digest\":\"{}\"}}",
            workspace.revision_digest
        )
        .len();
        println!(
            "remote traffic target_bytes={target_bytes} pages={} workspace_bytes={workspace_bytes} patch_page_response_bytes={page_bytes} revision_metadata_bytes={revision_bytes}",
            workspace.pages.len()
        );
    }
}

#[test]
fn snapshot_receipt_count_matrix() {
    if !enabled() {
        return;
    }
    for receipts in [10usize, 100, 1000] {
        let workspace = workspace_with_pages(1);
        let payload = serde_json::to_vec(&workspace).unwrap();
        let mut store = std::collections::BTreeMap::new();
        let start = Instant::now();
        for index in 0..receipts {
            let fingerprint = ClusterMutationIdentity::fingerprint(
                "workspace-snapshot",
                &workspace.settings.id,
                &payload,
            );
            store.insert(format!("snapshot-{index}"), fingerprint);
        }
        println!(
            "receipt matrix receipts={receipts} elapsed_ms={:.2} bytes={}",
            start.elapsed().as_secs_f64() * 1000.0,
            store.len()
        );
    }
}
