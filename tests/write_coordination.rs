//! Measurement-only write coordination harness (spec-373, spec-392).
//!
//! Run with `ION_OF_NOTES_WRITE_BENCH=1 cargo test --release \
//! --no-default-features --test write_coordination -- --nocapture`.
//! The default gate runs no timing.

use ion_of_notes::auth::{
    Account, AuthStore, LoginInput, MemoryAuthStore, SessionResponse, hash_password,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Block, BlockKind, Page, Workspace, now_iso};
use ion_of_notes::server::{ApiRequest, Method, RequestTransport, WorkspaceServer};
use ion_of_notes::store::{NoCollabStore, NoStore, WorkspaceStore};
use ion_of_notes::webhooks::{WebhookEventType, WebhookSubscriptionInput};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn percentile(values: &[Duration], percent: usize) -> Duration {
    if values.is_empty() {
        return Duration::ZERO;
    }
    values[(values.len() - 1) * percent / 100]
}

#[derive(Clone, Copy)]
struct Sample {
    family: &'static str,
    request: Duration,
    wait: Duration,
    hold: Duration,
}

fn unthrottled(server: &mut WorkspaceServer) {
    server.set_plan(ion_of_notes::server::Plan::Business);
    server.configure_rate_limits(1_000_000, 1_000_000, Duration::from_secs(60));
}

fn workspace_fixture(pages: usize, blocks: usize, name: &str) -> Workspace {
    let mut workspace = Workspace::new(name);
    for page_index in 0..pages {
        let id = format!("wb-{page_index}");
        let mut page = Page::new(&id, format!("Write bench {page_index}"), "");
        page.blocks = (0..blocks)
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
    workspace
}

fn v2_header(request: ApiRequest) -> ApiRequest {
    request
        .with_header("ion-of-notes-version", "2026-11-08")
        .with_header("authorization", "Bearer owner-token")
}

fn block_write_request(page_index: usize, thread_index: usize) -> ApiRequest {
    v2_header(ApiRequest::new(
        Method::Patch,
        format!("/api/v2/blocks/wb-{page_index}-b0"),
        Some(format!("{{\"text\":\"bench edit {thread_index}\"}}")),
    ))
}

fn pages_read_request() -> ApiRequest {
    v2_header(ApiRequest::new(Method::Get, "/api/pages", None))
}

fn measure(
    server: Arc<Mutex<WorkspaceServer>>,
    threads: usize,
    iterations: usize,
    make_request: impl Fn(usize, usize) -> (&'static str, ApiRequest) + Send + Sync + 'static,
) -> Vec<Sample> {
    let make_request = Arc::new(make_request);
    let samples = Arc::new(Mutex::new(Vec::with_capacity(threads * iterations)));
    let mut handles = Vec::new();
    for thread_index in 0..threads {
        let server = Arc::clone(&server);
        let samples = Arc::clone(&samples);
        let make_request = Arc::clone(&make_request);
        handles.push(std::thread::spawn(move || {
            for iteration in 0..iterations {
                let (family, request) = make_request(thread_index, iteration);
                let wait_started = Instant::now();
                let mut guard = server.lock().unwrap();
                let wait = wait_started.elapsed();
                let hold_started = Instant::now();
                let response = guard.handle(&request);
                let hold = hold_started.elapsed();
                let request_time = wait_started.elapsed();
                drop(guard);
                assert!(
                    (200..300).contains(&response.status),
                    "{} {} returned {}: {}",
                    request.method.as_str(),
                    request.path,
                    response.status,
                    response.body
                );
                samples.lock().unwrap().push(Sample {
                    family,
                    request: request_time,
                    wait,
                    hold,
                });
            }
        }));
    }
    for handle in handles {
        handle.join().expect("bench thread");
    }
    let result = samples.lock().unwrap().clone();
    assert_eq!(result.len(), threads * iterations);
    result
}

fn report(label: &str, samples: &[Sample]) {
    let mut families: Vec<&'static str> = samples.iter().map(|sample| sample.family).collect();
    families.sort_unstable();
    families.dedup();
    for family in families {
        let selected: Vec<&Sample> = samples
            .iter()
            .filter(|sample| sample.family == family)
            .collect();
        let mut requests: Vec<Duration> = selected.iter().map(|sample| sample.request).collect();
        let mut waits: Vec<Duration> = selected.iter().map(|sample| sample.wait).collect();
        let mut holds: Vec<Duration> = selected.iter().map(|sample| sample.hold).collect();
        requests.sort_unstable();
        waits.sort_unstable();
        holds.sort_unstable();
        let request_p99 = percentile(&requests, 99);
        let wait_p99 = percentile(&waits, 99);
        let hold_p99 = percentile(&holds, 99);
        let request_wait_overlap = selected
            .iter()
            .filter(|sample| sample.request >= request_p99 && sample.wait >= wait_p99)
            .count();
        let request_hold_overlap = selected
            .iter()
            .filter(|sample| sample.request >= request_p99 && sample.hold >= hold_p99)
            .count();
        println!(
            "  {label}/{family}: n={} request p50={:?} p95={:?} p99={:?} max={:?} | wait p50={:?} p95={:?} p99={:?} max={:?} | hold p50={:?} p95={:?} p99={:?} max={:?} | tail overlap request&wait={request_wait_overlap} request&hold={request_hold_overlap}",
            selected.len(),
            percentile(&requests, 50),
            percentile(&requests, 95),
            percentile(&requests, 99),
            requests.last().copied().unwrap_or_default(),
            percentile(&waits, 50),
            percentile(&waits, 95),
            percentile(&waits, 99),
            waits.last().copied().unwrap_or_default(),
            percentile(&holds, 50),
            percentile(&holds, 95),
            percentile(&holds, 99),
            holds.last().copied().unwrap_or_default(),
        );
    }
}

struct DelayedWorkspaceStore(Duration);

impl WorkspaceStore for DelayedWorkspaceStore {
    fn persist(&self, _workspace: &Workspace) -> std::io::Result<()> {
        std::thread::sleep(self.0);
        Ok(())
    }
}

fn run_mixed(label: &str, workspace: &Workspace, same_page: bool, iterations: usize) {
    let mut server = WorkspaceServer::new(workspace.clone());
    unthrottled(&mut server);
    server.enable_read_snapshots();
    let server = Arc::new(Mutex::new(server));
    let read = Arc::new(pages_read_request());
    let writes: Vec<Arc<ApiRequest>> = (0..8)
        .map(|thread| {
            let page = if same_page { 0 } else { thread };
            Arc::new(block_write_request(page, thread))
        })
        .collect();
    let samples = measure(server, 8, iterations, move |thread, iteration| {
        let write = thread % 2 == 0 && iteration % 2 == 1;
        if write {
            ("write", (*writes[thread]).clone())
        } else {
            ("read", (*read).clone())
        }
    });
    report(label, &samples);
}

fn run_snapshot_writes(label: &str, workspace: &Workspace, snapshots: bool) {
    let mut server = WorkspaceServer::new(workspace.clone());
    unthrottled(&mut server);
    if snapshots {
        server.enable_read_snapshots();
    }
    let server = Arc::new(Mutex::new(server));
    let samples = measure(server, 8, 40, move |thread, iteration| {
        let page = (thread + iteration) % 64;
        ("write", block_write_request(page, thread))
    });
    report(label, &samples);
}

fn run_slow_persistence(workspace: &Workspace) {
    let mut server = WorkspaceServer::with_store(
        workspace.clone(),
        DelayedWorkspaceStore(Duration::from_millis(2)),
    );
    unthrottled(&mut server);
    server.enable_read_snapshots();
    let server = Arc::new(Mutex::new(server));
    let samples = measure(server, 4, 25, move |thread, iteration| {
        let page = (thread * 7 + iteration) % 100;
        ("write", block_write_request(page, thread))
    });
    report("slow-persistence", &samples);
}

fn run_large_media(workspace: &Workspace) -> std::io::Result<()> {
    let directory =
        std::env::temp_dir().join(format!("ion-of-notes-write-bench-{}", uuid::Uuid::new_v4()));
    let mut server = WorkspaceServer::new(workspace.clone());
    unthrottled(&mut server);
    server.configure_upload_limits(8 * 1024 * 1024, 64 * 1024 * 1024);
    server.use_uploads_dir(directory.clone());
    server.enable_read_snapshots();
    let server = Arc::new(Mutex::new(server));
    let payload = Arc::new({
        let mut bytes = vec![0u8; 4 * 1024 * 1024];
        let header = b"\x00\x00\x00\x18ftypisom\x00\x00";
        bytes[..header.len()].copy_from_slice(header);
        bytes
    });
    let samples = measure(server, 2, 3, move |_thread, _iteration| {
        let mut request = v2_header(ApiRequest::new(
            Method::Post,
            "/api/v2/media/video?page_id=wb-0",
            None,
        ));
        request.body_bytes = Some(payload.to_vec());
        ("media-write", request)
    });
    report("large-media-upload", &samples);
    std::fs::remove_dir_all(directory)
}

fn authenticated_workspace() -> WorkspaceServer {
    let workspace = Workspace::seed("write-bench-auth");
    let collab = CollabState::new();
    let owner = collab
        .members
        .iter()
        .find(|member| member.role == ion_of_notes::collab::Role::Owner)
        .expect("owner");
    let store = MemoryAuthStore::default();
    store
        .upsert_account(&Account {
            id: format!("account-{}", owner.id),
            member_id: owner.id.clone(),
            email: owner.email.to_lowercase(),
            password_hash: hash_password("bench-secret").unwrap(),
            created_at: now_iso(),
        })
        .unwrap();
    WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, NoCollabStore, store)
}

fn run_authenticated_activity() {
    let mut server = authenticated_workspace();
    unthrottled(&mut server);
    let login = ApiRequest::new(
        Method::Post,
        "/api/v2/auth/login",
        Some(
            serde_json::to_string(&LoginInput {
                email: "owner@workspace.local".into(),
                password: "bench-secret".into(),
            })
            .unwrap(),
        ),
    )
    .with_header("ion-of-notes-version", "2026-11-08");
    let response = server.handle(&login);
    assert_eq!(response.status, 200, "{}", response.body);
    let token: SessionResponse = serde_json::from_str::<serde_json::Value>(&response.body)
        .ok()
        .and_then(|value| value.get("data").cloned())
        .and_then(|value| serde_json::from_value(value).ok())
        .expect("login token");
    let server = Arc::new(Mutex::new(server));
    let token = Arc::new(token.token);
    let samples = measure(server, 8, 20, move |_thread, _iteration| {
        let request = ApiRequest::new(Method::Get, "/api/v2/pages", None)
            .with_header("ion-of-notes-version", "2026-11-08")
            .with_header("authorization", format!("Bearer {}", token.as_str()));
        ("authenticated-read", request)
    });
    report("authentication", &samples);
}

fn run_webhook_queue_writes(workspace: &Workspace) {
    let page_bodies: Vec<Arc<String>> = (0..100)
        .map(|page| {
            Arc::new(
                serde_json::to_string(workspace.page(&format!("wb-{page}")).unwrap())
                    .expect("page body"),
            )
        })
        .collect();
    let mut server = WorkspaceServer::with_store(workspace.clone(), NoStore);
    unthrottled(&mut server);
    server.allow_insecure_webhooks(true);
    let subscription = server
        .create_webhook(WebhookSubscriptionInput {
            url: "http://127.0.0.1:9/hook".into(),
            events: vec![WebhookEventType::PageContentUpdated],
        })
        .expect("webhook subscription");
    server
        .verify_webhook(&subscription.id, &subscription.verification_token)
        .expect("verify webhook");
    server.enable_read_snapshots();
    let server = Arc::new(Mutex::new(server));
    let samples = measure(server, 8, 25, move |thread, iteration| {
        let page = (thread + iteration) % 100;
        (
            "webhook-write",
            v2_header(ApiRequest::new(
                Method::Patch,
                format!("/api/v2/pages/wb-{page}"),
                Some((*page_bodies[page]).clone()),
            )),
        )
    });
    report("webhook-queue-writes", &samples);
}

#[test]
fn write_contention_baseline_is_measured_not_assumed() {
    if std::env::var_os("ION_OF_NOTES_WRITE_BENCH").is_none() {
        return;
    }
    let workspace = workspace_fixture(500, 10, "write-bench");
    println!(
        "write coordination (spec-392): fixture=500 pages x 10 blocks, commit={}, profile={}",
        std::env::var("GITHUB_SHA").unwrap_or_else(|_| "local".into()),
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
    );
    run_mixed("mixed-distinct-pages", &workspace, false, 50);
    run_mixed("mixed-same-page", &workspace, true, 50);
    run_mixed("sustained-distinct-pages", &workspace, false, 200);
    run_snapshot_writes("writes-without-snapshots", &workspace, false);
    run_snapshot_writes("writes-with-snapshots", &workspace, true);
    run_slow_persistence(&workspace);
    run_large_media(&workspace).expect("large media scenario");
    run_authenticated_activity();
    run_webhook_queue_writes(&workspace);
}
