//! Measurement-only write coordination harness (spec-373).
//!
//! Run with `ION_OF_NOTES_WRITE_BENCH=1 cargo test --no-default-features --test
//! write_coordination -- --nocapture`. The default gate runs no timing.

use ion_of_notes::model::{Block, BlockKind, Page, Workspace};
use ion_of_notes::server::{ApiRequest, Method, RequestTransport, WorkspaceServer};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    let server = Arc::new(Mutex::new(WorkspaceServer::new(workspace)));
    server.lock().unwrap().enable_read_snapshots();
    let mut handles = Vec::new();
    let samples = Arc::new(Mutex::new(Vec::new()));
    for thread_index in 0..8 {
        let server = Arc::clone(&server);
        let samples = Arc::clone(&samples);
        handles.push(std::thread::spawn(move || {
            for iteration in 0..50 {
                let request = if iteration % 2 == 0 {
                    ApiRequest::new(Method::Get, "/api/pages", None)
                } else if thread_index % 2 == 0 {
                    ApiRequest::new(
                        Method::Put,
                        "/api/workspace",
                        Some(serde_json::to_string(&server.lock().unwrap().workspace).unwrap()),
                    )
                } else {
                    ApiRequest::new(Method::Get, "/api/pages", None)
                };
                let started = Instant::now();
                let response = server.lock().unwrap().handle(&request);
                let elapsed = started.elapsed();
                assert!(response.status < 500, "{}", response.body);
                samples.lock().unwrap().push(elapsed);
            }
        }));
    }
    for handle in handles {
        handle.join().expect("bench thread");
    }
    let mut values = samples.lock().unwrap().clone();
    values.sort_unstable();
    let p = |percent: usize| values[(values.len().saturating_sub(1) * percent) / 100];
    println!(
        "write coordination: samples={} writes=8x50 p50={:?} p95={:?} max={:?}",
        values.len(),
        p(50),
        p(95),
        values.last().copied().unwrap_or(Duration::ZERO)
    );
}
