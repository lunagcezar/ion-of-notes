//! Opt-in E2EE catalog, device directory and MLS history benchmark (spec 0662).
//!
//! ```text
//! ION_OF_NOTES_PERF=1 cargo test --no-default-features --test e2ee_perf -- --nocapture
//! ```

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use ion_of_notes::model::{
    Access, Block, BlockKind, DeviceIdentity, DeviceRecord, EncryptedE2eePage, MlsChange,
    MlsDevice, MlsGroupState, MlsTransition, Page, WorkspaceContentMode, decrypt_workspace_pages,
    derive_page_key, encrypt_page_content, generate_content_key, now_iso, validate_mls_key_package,
};

fn enabled() -> bool {
    std::env::var("ION_OF_NOTES_PERF").ok().as_deref() == Some("1")
}

fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        let rest = line.strip_prefix("VmHWM:")?;
        rest.split_whitespace().next()?.parse().ok()
    })
}

fn print_ms(label: &str, elapsed: std::time::Duration) {
    println!("{label}: {:.1} ms", elapsed.as_secs_f64() * 1000.0);
}

#[test]
fn e2ee_large_catalog_devices_history_benchmark() {
    if !enabled() {
        return;
    }
    const WORKSPACE: &str = "e2ee-perf";
    const PAGES: usize = 500;
    const BLOCKS_PER_PAGE: usize = 4;

    // Large encrypted page catalog.
    let workspace_key = generate_content_key().unwrap();
    let mut records = Vec::with_capacity(PAGES);
    let mut plaintext_bytes = 0usize;
    let start = Instant::now();
    for index in 0..PAGES {
        let page_id = format!("page-{index}");
        let mut page = Page::new(&page_id, format!("Encrypted page {index}"), "");
        page.blocks = (0..BLOCKS_PER_PAGE)
            .map(|block| {
                Block::new(
                    format!("{page_id}-b{block}"),
                    BlockKind::Paragraph,
                    format!("private text page {index} block {block}"),
                )
            })
            .collect();
        plaintext_bytes += serde_json::to_vec(&page).unwrap().len();
        let key = derive_page_key(&workspace_key, WORKSPACE, &page_id).unwrap();
        let blob = encrypt_page_content(&page, &key, WORKSPACE).unwrap();
        records.push(EncryptedE2eePage {
            page_id,
            blob,
            revision: 1,
            updated_at: now_iso(),
            updated_by: "m-owner".into(),
        });
    }
    let encrypt_time = start.elapsed();
    print_ms(&format!("encrypt {PAGES} pages"), encrypt_time);
    let encoded = serde_json::to_vec(&records).unwrap();
    println!(
        "encrypted catalog size: {:.1} KiB (plaintext {:.1} KiB)",
        encoded.len() as f64 / 1024.0,
        plaintext_bytes as f64 / 1024.0
    );
    let start = Instant::now();
    let decrypted = decrypt_workspace_pages(&workspace_key, WORKSPACE, &records).unwrap();
    let decrypt_time = start.elapsed();
    assert_eq!(decrypted.len(), PAGES);
    print_ms(&format!("decrypt {PAGES} pages"), decrypt_time);
    let start = Instant::now();
    let delta = records.iter().take(10).cloned().collect::<Vec<_>>();
    let changed = decrypt_workspace_pages(&workspace_key, WORKSPACE, &delta).unwrap();
    print_ms("incremental decrypt 10 changed pages", start.elapsed());
    assert_eq!(changed.len(), 10);
    let _ = WorkspaceContentMode::E2ee;

    // Device directory bound (maximum active devices per member is 64).
    const DEVICES: usize = 64;
    let start = Instant::now();
    let mut records = Vec::with_capacity(DEVICES);
    let mut packages = Vec::with_capacity(DEVICES);
    for index in 0..DEVICES {
        let identity = DeviceIdentity::generate(
            WORKSPACE,
            "m-owner",
            &format!("device-{index}"),
            "Benchmark",
        )
        .unwrap();
        let enrollment = identity.enrollment(None).unwrap();
        let record = DeviceRecord {
            workspace_id: WORKSPACE.into(),
            member_id: "m-owner".into(),
            device_id: enrollment.device_id,
            label: enrollment.label,
            signing_key: enrollment.signing_key,
            hpke_key: enrollment.hpke_key,
            self_signature: enrollment.self_signature,
            created_at: now_iso(),
            approved_by: None,
            approval_signature: None,
            revoked_at: None,
            revoked_by: None,
            revocation_signature: None,
            key_envelope: None,
            trusted_at: Some(now_iso()),
            trusted_by: Some("self".into()),
        };
        let package = MlsDevice::new(identity).generate_key_package().unwrap();
        assert!(validate_mls_key_package(&record, &package).is_ok());
        records.push(record);
        packages.push(package);
    }
    print_ms(
        &format!("enroll and validate {DEVICES} devices"),
        start.elapsed(),
    );
    let start = Instant::now();
    for (record, package) in records.iter().zip(&packages) {
        assert!(validate_mls_key_package(record, package).is_ok());
    }
    print_ms(
        &format!("revalidate {DEVICES} KeyPackages"),
        start.elapsed(),
    );

    // Bounded MLS transition history and save receipts.
    let transitions = (0..80u64)
        .map(|index| MlsTransition {
            request_id: uuid::Uuid::new_v4(),
            signature: "sig".into(),
            start_epoch: index,
            changes: vec![MlsChange::Rotate {
                commit: "commit".into(),
            }],
        })
        .collect::<Vec<_>>();
    let mut group = MlsGroupState {
        epoch: 80,
        grants: BTreeMap::from([("m-owner".into(), Access::Full)]),
        devices: BTreeSet::from(["device-0".into()]),
        transitions,
        save_receipts: Vec::new(),
        history_floor: 0,
    };
    let start = Instant::now();
    group.compact_transitions(64);
    assert_eq!(group.transitions.len(), 64);
    assert_eq!(group.history_floor, 16);
    print_ms("compact 80 transitions", start.elapsed());
    let start = Instant::now();
    let serialized = serde_json::to_vec(&group).unwrap();
    let restored: MlsGroupState = serde_json::from_slice(&serialized).unwrap();
    assert_eq!(restored, group);
    print_ms("roundtrip 64-transition history", start.elapsed());
    println!("history serialized size: {} bytes", serialized.len());

    // MLS refresh checkpoint scaling (spec 0693). The refresh path now seals
    // one baseline checkpoint and replays successful pages only on failure;
    // report one-baseline cost against the legacy per-page checkpoint total.
    for groups in [10usize, 50usize] {
        let identity = DeviceIdentity::generate(
            WORKSPACE,
            "m-owner",
            &format!("checkpoint-device-{groups}"),
            "Benchmark",
        )
        .unwrap();
        let mut device = MlsDevice::new(identity);
        for index in 0..groups {
            device
                .create_page_group(WORKSPACE, &format!("checkpoint-page-{index}"))
                .unwrap();
        }
        let start = Instant::now();
        let baseline = device.seal_checkpoint().unwrap();
        let baseline_time = start.elapsed();
        let start = Instant::now();
        for _ in 0..groups {
            let _ = device.seal_checkpoint().unwrap();
        }
        let legacy_time = start.elapsed();
        let start = Instant::now();
        let _ = device.restore_checkpoint(&baseline).unwrap();
        let restore_time = start.elapsed();
        print_ms(
            &format!("MLS refresh baseline checkpoint ({groups} groups)"),
            baseline_time,
        );
        print_ms(
            &format!("MLS legacy per-page checkpoints ({groups} groups)"),
            legacy_time,
        );
        print_ms(
            &format!("MLS restore baseline checkpoint ({groups} groups)"),
            restore_time,
        );
    }
}

/// Mixed-failure MLS refresh benchmark (spec 0708).
///
/// ```text
/// ION_OF_NOTES_PERF_MLS_MIXED=1 cargo test --no-default-features --test e2ee_perf mls_mixed -- --nocapture
/// ```
/// Optional `ION_OF_NOTES_PERF_MLS_MIXED_SCENARIOS=50,200` limits group counts.
#[test]
fn e2ee_mls_mixed_failure_refresh_benchmark() {
    if std::env::var("ION_OF_NOTES_PERF_MLS_MIXED").ok().as_deref() != Some("1") {
        return;
    }
    const WORKSPACE: &str = "e2ee-perf-mixed";
    let scenarios: Vec<usize> = std::env::var("ION_OF_NOTES_PERF_MLS_MIXED_SCENARIOS")
        .ok()
        .map(|value| {
            value
                .split(',')
                .filter_map(|item| item.trim().parse::<usize>().ok())
                .collect()
        })
        .filter(|items: &Vec<usize>| !items.is_empty())
        .unwrap_or_else(|| vec![50, 200, 1000]);
    for groups in scenarios {
        let identity = DeviceIdentity::generate(
            WORKSPACE,
            "m-owner",
            &format!("mixed-device-{groups}"),
            "Benchmark",
        )
        .unwrap();
        let mut device = MlsDevice::new(identity);
        let page_ids: Vec<String> = (0..groups)
            .map(|index| format!("mixed-page-{index}"))
            .collect();
        for page_id in &page_ids {
            device.create_page_group(WORKSPACE, page_id).unwrap();
        }
        let baseline = device.seal_checkpoint().unwrap();
        for failure_percent in [0usize, 10, 50] {
            let fail_every = if failure_percent > 0 {
                Some(100 / failure_percent)
            } else {
                None
            };
            let start = Instant::now();
            let mut applied: Vec<&str> = Vec::new();
            let mut replay_ops = 0usize;
            for (index, page_id) in page_ids.iter().enumerate() {
                let fails = fail_every.is_some_and(|step| (index + 1) % step == 0);
                if fails {
                    device = device.restore_checkpoint(&baseline).unwrap();
                    for previous in &applied {
                        let _ = device.page_epoch(previous).unwrap();
                        let _ = device.page_signing_keys(previous).unwrap();
                        replay_ops += 1;
                    }
                } else {
                    let _ = device.page_epoch(page_id).unwrap();
                    let _ = device.page_signing_keys(page_id).unwrap();
                    applied.push(page_id.as_str());
                }
            }
            let elapsed = start.elapsed();
            print_ms(
                &format!("MLS mixed refresh ({groups} groups, {failure_percent}% errors)"),
                elapsed,
            );
            println!(
                "MLS mixed refresh details: groups={groups} error_percent={failure_percent} replay_ops={replay_ops} peak_rss_kib={:?}",
                peak_rss_kib()
            );
        }
    }
}
