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
            if index > 0 && index % 4 == 0 && index / 4 < index {
                page.parent = Some(format!("remote-page-{}", index / 4));
            }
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
    let mut client = Client::with_token(rest.clone(), "owner-token");
    let mut sibling_client = Client::with_token(rest, "owner-token");
    let mut base_workspace = client.workspace_v2().expect("base workspace");
    let initial_confirmation = client
        .workspace_confirmation_since_v2(None)
        .expect("initial confirmation cursor");
    let mut cursor = initial_confirmation.collaboration_cursor;

    // Multiple structural mutations between confirmations must reconstruct
    // exactly and stay incremental.
    let duplicate = client
        .duplicate_page_v2("remote-page-0")
        .expect("duplicate subtree page");
    client
        .move_page_v2(&duplicate.id, Some("remote-page-1"))
        .expect("move duplicate");
    client
        .trash_page_v2(&duplicate.id)
        .expect("trash duplicate");
    client
        .restore_page_v2(&duplicate.id)
        .expect("restore duplicate");
    let structural_confirmation = client
        .workspace_confirmation_since_v2(Some(cursor))
        .expect("structural confirmation");
    assert!(
        !structural_confirmation.reset_required,
        "covered structural batch stays incremental"
    );
    let full_after_structural = client.workspace_v2().expect("full structural workspace");
    let reconstructed = structural_confirmation
        .apply_to(&base_workspace)
        .expect("structural confirmation reconstructs");
    assert_eq!(reconstructed, full_after_structural);
    assert_eq!(
        reconstructed.compute_revision_digest(),
        reconstructed.revision_digest
    );
    base_workspace = reconstructed;
    cursor = structural_confirmation.collaboration_cursor;

    let mut page = client.get_page_v2("remote-page-0").expect("remote page");
    let mut sibling = client.get_page_v2("remote-page-1").expect("sibling page");
    let mut total_samples = Vec::with_capacity(mutations);
    let mut patch_samples = Vec::with_capacity(mutations);
    let mut confirmation_samples = Vec::with_capacity(mutations);
    let mut reconstruct_samples = Vec::with_capacity(mutations);
    let mut serialize_samples = Vec::with_capacity(mutations);
    let mut validation_samples = Vec::with_capacity(mutations);
    let mut last_request_bytes = 0usize;
    let mut last_confirmation_bytes = 0usize;
    let mut fallbacks = 0usize;
    for edit in 0..mutations {
        // Simultaneous independent edit on another page before this save.
        sibling.title = format!("Sibling edit {edit}");
        sibling = sibling_client
            .update_page_v2(&sibling)
            .expect("sibling remote PATCH");
        page.title = format!("Remote incremental edit {edit}");
        let serialize_start = Instant::now();
        let request_body = serde_json::to_string(&page).expect("serialize page request");
        serialize_samples.push(serialize_start.elapsed());
        last_request_bytes = request_body.len();
        let start = Instant::now();
        let patch_start = Instant::now();
        let saved = client.update_page_v2(&page).expect("remote PATCH");
        patch_samples.push(patch_start.elapsed());
        let confirmation_start = Instant::now();
        let confirmation = client
            .workspace_confirmation_since_v2(Some(cursor))
            .expect("incremental confirmation");
        confirmation_samples.push(confirmation_start.elapsed());
        total_samples.push(start.elapsed());
        if confirmation.reset_required {
            fallbacks += 1;
            base_workspace = client.workspace_v2().expect("fallback full workspace");
            cursor = confirmation.collaboration_cursor;
            page = saved;
            continue;
        }
        last_confirmation_bytes = serde_json::to_vec(&confirmation).unwrap().len();
        let reconstruct_start = Instant::now();
        let confirmed = confirmation
            .apply_to(&base_workspace)
            .expect("reconstruct workspace");
        reconstruct_samples.push(reconstruct_start.elapsed());
        assert_eq!(
            confirmed.page("remote-page-0").unwrap().title,
            format!("Remote incremental edit {edit}")
        );
        assert_eq!(
            confirmed.page("remote-page-1").unwrap().title,
            format!("Sibling edit {edit}"),
            "confirmation delta includes simultaneous sibling edit"
        );
        assert_eq!(confirmed.pages.len(), base_workspace.pages.len());
        assert_eq!(
            confirmed.compute_revision_digest(),
            confirmed.revision_digest
        );
        let validation_start = Instant::now();
        let full_workspace = client.workspace_v2().expect("full validation workspace");
        assert_eq!(
            confirmed, full_workspace,
            "reconstructed confirmation must equal the full workspace"
        );
        validation_samples.push(validation_start.elapsed());
        base_workspace = confirmed;
        cursor = confirmation.collaboration_cursor;
        page = saved;
    }
    assert_eq!(fallbacks, 0);
    println!(
        "release remote incremental save pages={} mutations={mutations} request_bytes={last_request_bytes} confirmation_bytes={last_confirmation_bytes} workspace_bytes={workspace_bytes} fallback_rate={:.3} serialize_ms={:.3} patch_ms={:.3}/{:.3} confirmation_ms={:.3}/{:.3} reconstruct_ms={:.3}/{:.3} full_validation_ms={:.3} p50_ms={:.3} p95_ms={:.3} p99_ms={:.3}",
        base_workspace.pages.len(),
        fallbacks as f64 / mutations as f64,
        percentile_ms(&mut serialize_samples, 50),
        percentile_ms(&mut patch_samples, 50),
        percentile_ms(&mut patch_samples, 95),
        percentile_ms(&mut confirmation_samples, 50),
        percentile_ms(&mut confirmation_samples, 95),
        percentile_ms(&mut reconstruct_samples, 50),
        percentile_ms(&mut reconstruct_samples, 95),
        percentile_ms(&mut validation_samples, 50),
        percentile_ms(&mut total_samples, 50),
        percentile_ms(&mut total_samples, 95),
        percentile_ms(&mut total_samples, 99),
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

#[cfg(feature = "desktop")]
#[test]
fn release_e2ee_encrypted_editor_frame_benchmark() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::initialize_e2ee_workspace;
    use ion_of_notes::model::{
        EncryptedE2eePageInput, Workspace, derive_page_key, encrypt_page_content,
    };
    use ion_of_notes::server::WorkspaceServer;
    use ion_of_notes::ui::IonOfNotesApp;
    use std::sync::Arc;

    if !enabled() {
        return;
    }
    let frame_blocks = numbers(
        "ION_OF_NOTES_RELEASE_PERF_E2EE_FRAME_BLOCKS",
        &[100, 1000, 5000],
    );
    for blocks in frame_blocks {
        let workspace_id = format!("release-e2ee-frames-{blocks}");
        let mut workspace = Workspace::default();
        workspace.settings.id = workspace_id.clone();
        workspace.settings.onboarding_completed = true;
        let credentials: Arc<dyn CredentialStore> = Arc::new(MemoryCredentialStore::default());
        let mut client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
            workspace.clone(),
        ))));
        let setup =
            initialize_e2ee_workspace(&mut client, &workspace_id, "m-owner", credentials.as_ref())
                .expect("initialize E2EE benchmark workspace");
        let mut page = Page::new("encrypted-frame-page", "Encrypted frame page", "");
        page.blocks = (0..blocks)
            .map(|index| {
                Block::new(
                    format!("encrypted-frame-block-{index}"),
                    BlockKind::Paragraph,
                    format!("Encrypted frame body {index}"),
                )
            })
            .collect();
        let page_key =
            derive_page_key(&setup.content_key, &workspace_id, "encrypted-frame-page").unwrap();
        client
            .put_e2ee_page_v2(
                "encrypted-frame-page",
                &EncryptedE2eePageInput {
                    blob: encrypt_page_content(&page, &page_key, &workspace_id).unwrap(),
                    expected_revision: Some(0),
                },
            )
            .expect("store encrypted benchmark page");
        let workspace = client.workspace().expect("workspace after E2EE setup");
        let ctx = egui::Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = IonOfNotesApp::with_client(&creation, None, client, workspace);
        app.set_e2ee_credential_store(credentials);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1320.0, 900.0));
        fn render_frame(
            ctx: &egui::Context,
            app: &mut IonOfNotesApp,
            screen: egui::Rect,
            time: f64,
        ) -> std::time::Duration {
            let mut frame = eframe::Frame::_new_kittest();
            let start = Instant::now();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| eframe::App::ui(app, ui, &mut frame),
            );
            output.textures_delta.clear();
            start.elapsed()
        }
        // Warm up unlock/decrypt/editor projection before measuring steady
        // frames; the first frame remains a separate diagnostic.
        let first_frame = render_frame(&ctx, &mut app, screen, 0.0);
        for frame in 1..=3 {
            render_frame(&ctx, &mut app, screen, frame as f64 * 0.016);
        }
        let tree = app.accessibility_tree(screen, 1.0);
        let projected_blocks = tree
            .nodes
            .iter()
            .filter(|(_, node)| {
                node.value()
                    .is_some_and(|value| value.starts_with("Encrypted frame body "))
            })
            .count();
        assert_eq!(
            projected_blocks, blocks,
            "E2EE encrypted editor must project every encrypted block"
        );
        let mut samples = Vec::with_capacity(10);
        for frame in 0..10 {
            samples.push(render_frame(
                &ctx,
                &mut app,
                screen,
                4.0 + frame as f64 * 0.016,
            ));
        }
        println!(
            "release E2EE frames blocks={blocks} projected_blocks={projected_blocks} first_frame_ms={:.2} steady_frames=10 p50_ms={:.2} p95_ms={:.2} max_ms={:.2}",
            first_frame.as_secs_f64() * 1000.0,
            percentile_ms(&mut samples, 50),
            percentile_ms(&mut samples, 95),
            samples
                .iter()
                .map(|sample| sample.as_secs_f64() * 1000.0)
                .fold(0.0_f64, f64::max)
        );
    }
}

#[test]
fn release_accumulated_confirmation_benchmark() {
    use ion_of_notes::client::Client;
    use ion_of_notes::model::{Page, Workspace};
    use ion_of_notes::remote::RemoteRest;
    use ion_of_notes::server::{Plan, WorkspaceServer, web::router};
    use std::collections::HashMap;

    if !enabled() {
        return;
    }
    let pages_count = env_usize("ION_OF_NOTES_RELEASE_PERF_ACCUMULATED_PAGES", 500);
    let batches: Vec<usize> = std::env::var("ION_OF_NOTES_RELEASE_PERF_ACCUMULATED_BATCHES")
        .ok()
        .map(|value| {
            value
                .split(',')
                .filter_map(|item| item.trim().parse::<usize>().ok())
                .collect()
        })
        .filter(|items: &Vec<usize>| !items.is_empty())
        .unwrap_or_else(|| vec![1, 10, 50, 200]);
    for batch in batches {
        let mut workspace = Workspace::new(&format!("release-accumulated-{batch}"));
        let pages: Vec<Page> = (0..pages_count)
            .map(|index| {
                let id = format!("accumulated-page-{index}");
                let mut page = Page::new(&id, format!("Accumulated page {index}"), "");
                page.blocks = vec![Block::new(
                    format!("{id}-b0"),
                    BlockKind::Paragraph,
                    format!("accumulated body {index}"),
                )];
                page
            })
            .collect();
        workspace.replace_pages(pages);
        workspace.bump_version();
        let workspace_bytes = serde_json::to_vec(&workspace).unwrap().len();
        let mut server = WorkspaceServer::new(workspace);
        server.set_plan(Plan::Business);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (base_url, handle) = runtime.block_on(common::start_loopback(router(server)));
        let mut client =
            Client::with_token(RemoteRest::connect(&base_url, "owner-token"), "owner-token");
        let base_workspace = client.workspace_v2().expect("base workspace");
        let initial = client
            .workspace_confirmation_since_v2(None)
            .expect("initial confirmation");
        let cursor = initial.collaboration_cursor;
        let mut pages_cache: HashMap<String, Page> = HashMap::new();
        for edit in 0..batch {
            let id = format!("accumulated-page-{}", edit % pages_count);
            let page = pages_cache.entry(id.clone()).or_insert_with(|| {
                base_workspace
                    .page(&id)
                    .cloned()
                    .expect("benchmark page exists")
            });
            page.title = format!("Accumulated batch {batch} edit {edit}");
            let saved = client.update_page_v2(page).expect("accumulated PATCH");
            *page = saved;
        }
        let started = Instant::now();
        let confirmation = client
            .workspace_confirmation_since_v2(Some(cursor))
            .expect("accumulated confirmation");
        let confirmation_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert!(
            !confirmation.reset_required,
            "accumulated batch must stay incremental"
        );
        let changed_pages = confirmation.pages.len();
        assert_eq!(changed_pages, batch.min(pages_count));
        let started = Instant::now();
        let reconstructed = confirmation
            .apply_to(&base_workspace)
            .expect("reconstruct accumulated confirmation");
        let reconstruct_ms = started.elapsed().as_secs_f64() * 1000.0;
        let full = client.workspace_v2().expect("full workspace validation");
        assert_eq!(
            reconstructed, full,
            "accumulated confirmation must equal full workspace"
        );
        assert_eq!(
            reconstructed.compute_revision_digest(),
            reconstructed.revision_digest
        );
        let confirmation_bytes = serde_json::to_vec(&confirmation).unwrap().len();
        println!(
            "release accumulated confirmation mutations={batch} unique_changed_pages={changed_pages} pages={} confirmation_bytes={confirmation_bytes} workspace_bytes={workspace_bytes} ratio={:.4} confirmation_ms={confirmation_ms:.3} reconstruct_ms={reconstruct_ms:.3} fallback_rate=0.000",
            full.pages.len(),
            confirmation_bytes as f64 / workspace_bytes.max(1) as f64,
        );
        handle.abort();
        drop(client);
        runtime.shutdown_timeout(std::time::Duration::from_secs(1));
    }
}

#[test]
fn release_large_subtree_structural_benchmark() {
    use ion_of_notes::client::Client;
    use ion_of_notes::model::{Page, Workspace, WorkspaceIntegrity};
    use ion_of_notes::remote::RemoteRest;
    use ion_of_notes::server::{OWNER_TOKEN, Plan, WorkspaceServer, web::router};

    if !enabled() {
        return;
    }
    let sizes = numbers("ION_OF_NOTES_RELEASE_PERF_SUBTREE_SIZES", &[100, 500, 1000]);
    for size in sizes {
        let mut workspace = Workspace::seed(&format!("release-subtree-{size}"));
        workspace.ensure_data_sources();
        workspace.ensure_views();
        let initial_pages = workspace.pages.len();
        let mut pages = workspace.pages.clone();
        for index in 0..size {
            let id = format!("large-subtree-{index}");
            let mut page = Page::new(&id, format!("Large subtree {index}"), "");
            page.parent = if index == 0 {
                None
            } else {
                Some(format!("large-subtree-{}", (index - 1) / 4))
            };
            page.blocks = vec![Block::new(
                format!("{id}-b0"),
                BlockKind::Paragraph,
                format!("large subtree body {index}"),
            )];
            pages.push(page);
        }
        workspace.replace_pages(pages);
        workspace.normalize_subpage_lists();
        workspace.bump_version();
        WorkspaceIntegrity::validate(&workspace).expect("large subtree fixture integrity");
        let mut server = WorkspaceServer::new(workspace);
        server.set_plan(Plan::Business);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (base_url, handle) = runtime.block_on(common::start_loopback(router(server)));
        let mut client =
            Client::with_token(RemoteRest::connect(&base_url, OWNER_TOKEN), OWNER_TOKEN);
        let baseline = client.workspace_v2().expect("large subtree baseline");
        assert_eq!(baseline.pages.len(), initial_pages + size);
        assert_eq!(baseline.subtree_ids("large-subtree-0").len(), size);

        let started = Instant::now();
        let trashed = client
            .trash_page_v2("large-subtree-0")
            .expect("trash large subtree");
        let trash_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(trashed.len(), size);
        let started = Instant::now();
        let restored = client
            .restore_page_v2("large-subtree-0")
            .expect("restore large subtree");
        let restore_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(restored.len(), size);
        let started = Instant::now();
        let moved = client
            .move_page_v2("large-subtree-0", Some("p-home"))
            .expect("move large subtree");
        let move_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(moved.parent.as_deref(), Some("p-home"));
        let started = Instant::now();
        let removed = client
            .delete_page_v2("large-subtree-0")
            .expect("delete large subtree");
        let delete_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(removed.len(), size);
        let final_workspace = client
            .workspace_v2()
            .expect("large subtree final workspace");
        assert_eq!(final_workspace.pages.len(), initial_pages);
        assert!(WorkspaceIntegrity::validate(&final_workspace).is_ok());
        assert_eq!(
            final_workspace.compute_revision_digest(),
            final_workspace.revision_digest
        );
        println!(
            "release large subtree pages={size} workspace_pages={} trash_ms={trash_ms:.2} restore_ms={restore_ms:.2} move_ms={move_ms:.2} delete_ms={delete_ms:.2}",
            baseline.pages.len()
        );
        handle.abort();
        drop(client);
        runtime.shutdown_timeout(std::time::Duration::from_secs(1));
    }
}
