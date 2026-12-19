//! Measurement-only write coordination harness (spec-373).
//!
//! Run with `ION_OF_NOTES_WRITE_BENCH=1 cargo test --release \
//! --no-default-features --test write_coordination -- --nocapture`.
//! The default gate runs no timing.

use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
use ion_of_notes::server::{ApiRequest, Method, RequestTransport, WorkspaceServer};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn percentile(values: &[Duration], percent: usize) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    values[(values.len() - 1) * percent / 100]
}

#[test]
fn write_contention_baseline_is_measured_not_assumed() {
    if std::env::var_os("ION_OF_NOTES_WRITE_BENCH").is_none() {
        return;
    }
    let mut workspace = Workspace::new("write-bench");
    for page_index in 0..500 {
        let id = format!("wb-{page_index}");
        let mut page = Page::new(&id, format!("Write bench {page_index}"), "");
        page.blocks = (0..10)
            .map(|block| {
                Block::new(
                    format!("{id}-b{block}"),
                    BlockKind::Paragraph,
                    "Write contention baseline body.",
                )
            })
            .collect();
        workspace.add_page(page).expect("page");
    }
    println!(
        "write coordination: fixture=500 pages x 10 blocks, threads=8, 400 requests/scenario (writes=200 reads=200), commit={}, profile={}",
        std::env::var("GITHUB_SHA").unwrap_or_else(|_| "local".into()),
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
    );
    for same_page in [false, true] {
        let server = Arc::new(Mutex::new(WorkspaceServer::new(workspace.clone())));
        server.lock().unwrap().enable_read_snapshots();
        let mut read_request = ApiRequest::new(Method::Get, "/api/pages", None);
        read_request = read_request.with_header("ion-of-notes-version", "2026-11-08");
        let read_request = Arc::new(read_request);
        let mut handles = Vec::new();
        let totals = Arc::new(Mutex::new(Vec::new()));
        let waits = Arc::new(Mutex::new(Vec::new()));
        for thread_index in 0..8usize {
            let server = Arc::clone(&server);
            let totals = Arc::clone(&totals);
            let waits = Arc::clone(&waits);
            let read_request = Arc::clone(&read_request);
            let page_index = if same_page { 0 } else { thread_index };
            let write_request = Arc::new(
                ApiRequest::new(
                    Method::Patch,
                    format!("/api/v2/blocks/wb-{page_index}-b0"),
                    Some(format!("{{\"text\":\"bench edit {thread_index}\"}}")),
                )
                .with_header("ion-of-notes-version", "2026-11-08"),
            );
            handles.push(std::thread::spawn(move || {
                for iteration in 0..50usize {
                    let write = thread_index % 2 == 0 && iteration % 2 == 1;
                    let request = if write {
                        (*write_request).clone()
                    } else {
                        (*read_request).clone()
                    };
                    let wait_started = Instant::now();
                    let mut guard = server.lock().unwrap();
                    let wait = wait_started.elapsed();
                    let started = Instant::now();
                    let response = guard.handle(&request);
                    let elapsed = started.elapsed();
                    drop(guard);
                    assert!(response.status < 500, "{}", response.body);
                    if write {
                        assert_eq!(response.status, 200, "{}", response.body);
                    }
                    waits.lock().unwrap().push(wait);
                    totals.lock().unwrap().push(wait + elapsed);
                }
            }));
        }
        for handle in handles {
            handle.join().expect("bench thread");
        }
        let mut total_values = totals.lock().unwrap().clone();
        let mut wait_values = waits.lock().unwrap().clone();
        total_values.sort_unstable();
        wait_values.sort_unstable();
        let label = if same_page {
            "same-page"
        } else {
            "distinct-pages"
        };
        println!(
            "  {label}: request p50={:?} p95={:?} p99={:?} max={:?} | mutex wait p50={:?} p95={:?} p99={:?} max={:?}",
            percentile(&total_values, 50),
            percentile(&total_values, 95),
            percentile(&total_values, 99),
            total_values.last().copied().unwrap_or_default(),
            percentile(&wait_values, 50),
            percentile(&wait_values, 95),
            percentile(&wait_values, 99),
            wait_values.last().copied().unwrap_or_default()
        );
    }
}
