//! Opt-in release-mode E2EE, AccessKit and MLS matrix (spec 0773).
//!
//! ```text
//! ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture
//! ```
//! Optional: `ION_OF_NOTES_RELEASE_PERF_BLOCKS=100,1000,5000`,
//! `ION_OF_NOTES_RELEASE_PERF_GROUPS=50,200,1000`,
//! `ION_OF_NOTES_RELEASE_PERF_MUTATION_PAGES=10000`,
//! `ION_OF_NOTES_RELEASE_PERF_MUTATIONS=20`.

mod common;

use ion_of_notes::model::EncryptedE2eePage;
use ion_of_notes::model::{
    Block, BlockKind, DeviceIdentity, MlsDevice, Page, decrypt_workspace_pages, derive_page_key,
    encrypt_page_content, generate_content_key, now_iso,
};
use std::time::Instant;

fn enabled() -> bool {
    std::env::var("ION_OF_NOTES_RELEASE_PERF").ok().as_deref() == Some("1")
}

fn numbers(name: &str, default: &[usize]) -> Vec<usize> {
    std::env::var(name)
        .ok()
        .map(|value| {
            value
                .split(',')
                .filter_map(|item| item.trim().parse::<usize>().ok())
                .collect()
        })
        .filter(|items: &Vec<usize>| !items.is_empty())
        .unwrap_or_else(|| default.to_vec())
}

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

fn percentile_ms(samples: &mut [std::time::Duration], percent: usize) -> f64 {
    samples.sort_unstable();
    let index = (samples.len() - 1) * percent / 100;
    samples[index].as_secs_f64() * 1000.0
}

fn conflict_page(blocks: usize, salt: &str) -> Page {
    let mut page = Page::new("conflict-page", format!("Conflict {salt}"), "");
    page.blocks = (0..blocks)
        .map(|index| {
            Block::new(
                format!("conflict-b{index}"),
                BlockKind::Paragraph,
                format!("block {index} {salt}"),
            )
        })
        .collect();
    page
}

#[test]
fn release_e2ee_conflict_and_mls_matrix() {
    if !enabled() {
        return;
    }
    for blocks in numbers("ION_OF_NOTES_RELEASE_PERF_BLOCKS", &[100, 1000, 5000]) {
        use ion_of_notes::model::{ConfirmationController, Workspace};
        let mut base = Workspace::new("release-conflict");
        base.add_page(conflict_page(blocks, "base")).unwrap();
        base.page_mut("conflict-page").unwrap().title = "Shared conflict title".into();
        base.bump_version();
        let mut local = base.clone();
        *local.page_mut("conflict-page").unwrap() = conflict_page(blocks, "local");
        local.page_mut("conflict-page").unwrap().title = "Shared conflict title".into();
        let mut confirmed = base.clone();
        *confirmed.page_mut("conflict-page").unwrap() = conflict_page(blocks, "remote");
        confirmed.page_mut("conflict-page").unwrap().title = "Shared conflict title".into();
        confirmed.bump_version();
        let mut controller = ConfirmationController::new();
        let start = Instant::now();
        let outcome = controller.confirm(&base, &local, &confirmed);
        let elapsed = start.elapsed();
        assert_eq!(
            outcome.conflicts.len(),
            blocks,
            "the conflict controller must report every divergent block"
        );
        assert!(controller.has_conflicts());
        assert_eq!(
            outcome
                .workspace
                .page("conflict-page")
                .unwrap()
                .blocks
                .first()
                .unwrap()
                .text,
            "block 0 local",
            "the conflict controller retains the local draft"
        );
        println!(
            "release E2EE conflict comparison blocks={blocks} conflicts={} elapsed_ms={:.2}",
            outcome.conflicts.len(),
            elapsed.as_secs_f64() * 1000.0
        );
    }
    let workspace_key = generate_content_key().unwrap();
    for pages_count in [50usize, 200, 500] {
        let mut records = Vec::with_capacity(pages_count);
        let start = Instant::now();
        for index in 0..pages_count {
            let page_id = format!("perf-page-{index}");
            let mut page = Page::new(&page_id, format!("Page {index}"), "");
            page.blocks = vec![Block::new(
                format!("{page_id}-b0"),
                BlockKind::Paragraph,
                format!("private text {index}"),
            )];
            let key = derive_page_key(&workspace_key, "release-perf", &page_id).unwrap();
            let blob = encrypt_page_content(&page, &key, "release-perf").unwrap();
            records.push(EncryptedE2eePage {
                page_id,
                blob,
                revision: 1,
                updated_at: now_iso(),
                updated_by: "m-owner".into(),
            });
        }
        let encrypted = start.elapsed();
        let start = Instant::now();
        let decrypted = decrypt_workspace_pages(&workspace_key, "release-perf", &records).unwrap();
        assert_eq!(decrypted.len(), pages_count);
        println!(
            "release E2EE catalog pages={pages_count} encrypt_ms={:.2} decrypt_ms={:.2}",
            encrypted.as_secs_f64() * 1000.0,
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    for groups in numbers("ION_OF_NOTES_RELEASE_PERF_GROUPS", &[50, 200, 1000]) {
        let identity = DeviceIdentity::generate(
            "release-perf",
            "m-owner",
            &format!("release-device-{groups}"),
            "Benchmark",
        )
        .unwrap();
        let mut device = MlsDevice::new(identity);
        let start = Instant::now();
        for index in 0..groups {
            device
                .create_page_group("release-perf", &format!("mls-page-{index}"))
                .unwrap();
        }
        println!(
            "release MLS catalog groups={groups} create_ms={:.2}",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
}

#[test]
fn release_remote_incremental_save_with_idempotency_benchmark() {
    use ion_of_notes::client::Client;
    use ion_of_notes::remote::RemoteRest;
    use ion_of_notes::server::web::router;
    use ion_of_notes::server::{Plan, WorkspaceServer};

    if !enabled() {
        return;
    }
    let pages = env_usize("ION_OF_NOTES_RELEASE_PERF_REMOTE_PAGES", 10_000);
    let mutations = env_usize("ION_OF_NOTES_RELEASE_PERF_REMOTE_MUTATIONS", 10);
    let mut workspace = ion_of_notes::model::Workspace::new("release-remote-save");
    let pages: Vec<Page> = (0..pages)
        .map(|index| {
            let id = format!("remote-page-{index}");
            let mut page = Page::new(&id, format!("Remote page {index}"), "");
            page.blocks = vec![Block::new(
                format!("{id}-b0"),
                BlockKind::Paragraph,
                format!("remote body for page {index}"),
            )];
            page
        })
        .collect();
    workspace.replace_pages(pages);
    workspace.bump_version();
    let workspace_bytes = serde_json::to_vec(&workspace).unwrap().len();
    let mut server = WorkspaceServer::with_stores(
        workspace,
        ion_of_notes::collab::CollabState::new(),
        ion_of_notes::store::NoStore,
        ion_of_notes::store::NoCollabStore,
    );
    server.set_plan(Plan::Business);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let (base_url, handle) = runtime.block_on(common::start_loopback(router(server)));
    let rest = RemoteRest::connect(&base_url, "owner-token");
    let mut client = Client::with_token(rest, "owner-token");
    let mut base_workspace = client.workspace_v2().expect("base workspace");
    let initial_confirmation = client
        .workspace_confirmation_since_v2(None)
        .expect("initial confirmation cursor");
    let mut cursor = initial_confirmation.collaboration_cursor;
    let mut page = client.get_page_v2("remote-page-0").expect("remote page");
    let mut samples = Vec::with_capacity(mutations);
    let mut last_request_bytes = 0usize;
    let mut last_confirmation_bytes = 0usize;
    for edit in 0..mutations {
        page.title = format!("Remote incremental edit {edit}");
        last_request_bytes = serde_json::to_string(&page).unwrap().len();
        let start = Instant::now();
        let saved = client.update_page_v2(&page).expect("remote PATCH");
        let confirmation = client
            .workspace_confirmation_since_v2(Some(cursor))
            .expect("incremental confirmation");
        samples.push(start.elapsed());
        assert!(
            !confirmation.reset_required,
            "ordinary page save must use incremental confirmation"
        );
        last_confirmation_bytes = serde_json::to_vec(&confirmation).unwrap().len();
        let confirmed = confirmation
            .apply_to(&base_workspace)
            .expect("reconstruct workspace");
        assert_eq!(
            confirmed.page("remote-page-0").unwrap().title,
            format!("Remote incremental edit {edit}")
        );
        assert_eq!(confirmed.pages.len(), base_workspace.pages.len());
        base_workspace = confirmed;
        cursor = confirmation.collaboration_cursor;
        page = saved;
    }
    println!(
        "release remote incremental save pages={} mutations={mutations} request_bytes={last_request_bytes} confirmation_bytes={last_confirmation_bytes} workspace_bytes={workspace_bytes} p50_ms={:.3} p95_ms={:.3}",
        base_workspace.pages.len(),
        percentile_ms(&mut samples, 50),
        percentile_ms(&mut samples, 95),
    );
    handle.abort();
    runtime.shutdown_timeout(std::time::Duration::from_secs(1));
}

#[test]
fn release_incremental_mutation_10k_page_benchmark() {
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::server::{
        API_VERSION, ApiRequest, Envelope, Method, Plan, RequestTransport, WorkspaceServer,
    };
    use ion_of_notes::store::{SnapshotStore, SqliteStore};

    if !enabled() {
        return;
    }
    let pages = env_usize("ION_OF_NOTES_RELEASE_PERF_MUTATION_PAGES", 10_000);
    let mutations = env_usize("ION_OF_NOTES_RELEASE_PERF_MUTATIONS", 20);
    let mut workspace = ion_of_notes::model::Workspace::new("release-incremental");
    let pages: Vec<Page> = (0..pages)
        .map(|index| {
            let id = format!("mutation-page-{index}");
            let mut page = Page::new(&id, format!("Page {index}"), "");
            page.blocks = vec![Block::new(
                format!("{id}-b0"),
                BlockKind::Paragraph,
                format!("persistent body for page {index}"),
            )];
            page
        })
        .collect();
    workspace.replace_pages(pages);
    workspace.bump_version();
    let db = common::temp_path("release-incremental-mutation", "sqlite");
    let seed = SqliteStore::open(&db).expect("open benchmark store");
    seed.persist_snapshots(&workspace, &CollabState::new())
        .expect("seed benchmark store");
    let store = SqliteStore::open(&db).expect("reopen benchmark store");
    let loaded = store.load_workspace().expect("load").expect("workspace");
    let collab = store.load_collab().expect("load collab").expect("collab");
    let mut server =
        WorkspaceServer::with_stores(loaded.clone(), collab, store.clone(), store.clone());
    server.use_snapshot_store(store);
    server.set_plan(Plan::Business);
    let mut page = loaded.page("mutation-page-0").unwrap().clone();
    let mut samples = Vec::with_capacity(mutations);
    let mut last_request_bytes = 0usize;
    for edit in 0..mutations {
        page.title = format!("Incremental edit {edit}");
        let body = serde_json::to_string(&page).unwrap();
        last_request_bytes = body.len();
        let request = ApiRequest::new(Method::Patch, "/api/v2/pages/mutation-page-0", Some(body))
            .with_header("ion-of-notes-version", API_VERSION)
            .with_header("authorization", "Bearer owner-token");
        let start = Instant::now();
        let response = server.handle(&request);
        samples.push(start.elapsed());
        assert_eq!(response.status, 200, "{}", response.body);
        let envelope: Envelope<Page> =
            serde_json::from_str(&response.body).expect("decode updated page");
        page = envelope.data.expect("updated page");
        assert_eq!(page.title, format!("Incremental edit {edit}"));
    }
    assert_eq!(server.workspace.pages.len(), loaded.pages.len());
    assert_eq!(page.edit_revision, mutations as u64);
    let persisted = SqliteStore::open(&db)
        .expect("reopen after mutations")
        .load_workspace()
        .expect("load")
        .expect("workspace");
    assert_eq!(
        persisted.page("mutation-page-0").unwrap().title,
        format!("Incremental edit {}", mutations - 1)
    );
    assert_eq!(persisted.pages.len(), loaded.pages.len());
    println!(
        "release incremental mutation pages={} mutations={mutations} request_bytes={last_request_bytes} p50_ms={:.3} p95_ms={:.3}",
        loaded.pages.len(),
        percentile_ms(&mut samples, 50),
        percentile_ms(&mut samples, 95),
    );
    let _ = std::fs::remove_file(&db);
}

#[cfg(feature = "desktop")]
#[test]
fn release_accesskit_frame_projection_benchmark() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::server::WorkspaceServer;
    use ion_of_notes::ui::IonOfNotesApp;

    if !enabled() {
        return;
    }
    for blocks in numbers("ION_OF_NOTES_RELEASE_PERF_BLOCKS", &[100, 1000, 5000]) {
        let mut workspace = ion_of_notes::model::Workspace::seed("accesskit release");
        workspace.settings.landing_page = Some("p-home".into());
        if let Some(page) = workspace.page_mut("p-home") {
            page.blocks = (0..blocks)
                .map(|index| {
                    Block::new(
                        format!("ak-b{index}"),
                        BlockKind::Paragraph,
                        format!("Accessible block {index}"),
                    )
                })
                .collect();
        }
        let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut frame = eframe::Frame::_new_kittest();
        let mut app = IonOfNotesApp::with_client(&creation, None, client, workspace);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0));
        let start = Instant::now();
        for _ in 0..5 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| eframe::App::ui(&mut app, ui, &mut frame),
            );
            output.textures_delta.clear();
        }
        let elapsed = start.elapsed();
        let tree = app.accessibility_tree(screen, 1.0);
        let projected_blocks = tree
            .nodes
            .iter()
            .filter(|(_, node)| {
                node.value()
                    .is_some_and(|value| value.starts_with("Accessible block "))
            })
            .count();
        assert_eq!(
            projected_blocks, blocks,
            "AccessKit must project every page block for requested cardinality"
        );
        assert!(
            tree.nodes.len() >= blocks + 8,
            "AccessKit tree should include chrome in addition to block nodes"
        );
        println!(
            "release AccessKit projection blocks={blocks} nodes={} block_nodes={projected_blocks} frames=5 elapsed_ms={:.2}",
            tree.nodes.len(),
            elapsed.as_secs_f64() * 1000.0
        );
    }
}
