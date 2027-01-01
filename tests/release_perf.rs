//! Opt-in release-mode E2EE, AccessKit and MLS matrix (spec 0773).
//!
//! ```text
//! ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture
//! ```
//! Optional: `ION_OF_NOTES_RELEASE_PERF_BLOCKS=100,1000,5000`,
//! `ION_OF_NOTES_RELEASE_PERF_GROUPS=50,200,1000`.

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
        let local = conflict_page(blocks, "local");
        let remote = conflict_page(blocks, "remote");
        let start = Instant::now();
        let different = local
            .blocks
            .iter()
            .zip(remote.blocks.iter())
            .filter(|(left, right)| left != right)
            .count();
        println!(
            "release E2EE conflict comparison blocks={blocks} differing={different} elapsed_ms={:.2}",
            start.elapsed().as_secs_f64() * 1000.0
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
        println!(
            "release AccessKit projection blocks={blocks} frames=5 elapsed_ms={:.2}",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
}
