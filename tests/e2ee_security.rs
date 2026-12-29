//! E2EE security verification, backup recovery and release-gate tests (spec 611).

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{
    AttachmentMetadata, DeviceIdentity, EncryptedAttachmentRecord, EncryptedE2eePage,
    EncryptedRecoveryRecord, Workspace, WorkspaceContentMode, create_sync_update,
    decrypt_attachment, decrypt_page_content, decrypt_recovery_bundle, derive_attachment_key,
    derive_page_key, encrypt_attachment, encrypt_page_content, encrypt_recovery_bundle,
    generate_content_key, generate_recovery_key, hpke_open, hpke_seal, now_iso, recovery_record,
    verify_sync_chain,
};
use ion_of_notes::ops::{backup_workspace, restore_workspace};
use ion_of_notes::store::SqliteStore;

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn scan_bundle(path: &Path, forbidden: &[&[u8]]) {
    for entry in std::fs::read_dir(path).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            scan_bundle(&entry.path(), forbidden);
        } else {
            let bytes = std::fs::read(entry.path()).unwrap();
            for needle in forbidden {
                assert!(
                    !contains_bytes(&bytes, needle),
                    "bundle file {} leaked forbidden bytes {:?}",
                    entry.path().display(),
                    String::from_utf8_lossy(needle)
                );
            }
        }
    }
}

#[test]
fn e2ee_backup_restore_recovery_and_sync_chain_roundtrip_without_plaintext_leak() {
    let root = common::temp_dir("e2ee-security-roundtrip");
    let workspace_id = "ws-security";
    let workspace_key = generate_content_key().unwrap();
    let page_key = derive_page_key(&workspace_key, workspace_id, "p-home").unwrap();
    let attachment_key = derive_attachment_key(&page_key, workspace_id, "att-1").unwrap();
    let recovery_key = generate_recovery_key().unwrap();

    let mut page = Workspace::seed("security").page("p-home").unwrap().clone();
    page.title = "TOP_SECRET_BAK_TITLE_91".into();
    let page_blob = encrypt_page_content(&page, &page_key, workspace_id).unwrap();
    let metadata = AttachmentMetadata {
        filename: "TOP_SECRET_FILE_NAME_91.bin".into(),
        content_type: "application/octet-stream".into(),
    };
    let attachment_bytes = b"TOP_SECRET_ATTACHMENT_BYTES_91";
    let encrypted_attachment =
        encrypt_attachment(&attachment_key, &metadata, attachment_bytes, b"sec-aad").unwrap();

    let identity =
        DeviceIdentity::generate(workspace_id, "m-owner", "device-sec", "Laptop").unwrap();
    let signing_public = identity.signing_public_key().unwrap();
    let payload = BASE64.encode(b"encrypted CRDT update bytes");
    let sync_update =
        create_sync_update(&identity, workspace_id, "p-home", 0, 1, &payload, "").unwrap();

    let recovery_envelope = encrypt_recovery_bundle(
        &recovery_key,
        workspace_id,
        "m-owner",
        workspace_key.as_bytes(),
    )
    .unwrap();
    let recovery_record: EncryptedRecoveryRecord =
        recovery_record(recovery_envelope.clone(), "m-owner");

    let mut workspace = Workspace::default();
    workspace.name = "E2EE security".into();
    workspace.settings.id = workspace_id.into();
    workspace.settings.content_mode = WorkspaceContentMode::E2ee;
    let mut collab = CollabState::new();
    collab.e2ee_pages.insert(
        "p-home".into(),
        EncryptedE2eePage {
            page_id: "p-home".into(),
            blob: page_blob.clone(),
            revision: 1,
            updated_at: now_iso(),
            updated_by: "m-owner".into(),
        },
    );
    collab.e2ee_attachments.insert(
        "att-1".into(),
        EncryptedAttachmentRecord {
            attachment_id: "att-1".into(),
            page_id: Some("p-home".into()),
            encrypted: encrypted_attachment.clone(),
            revision: 1,
            updated_at: now_iso(),
            updated_by: "m-owner".into(),
        },
    );
    collab
        .e2ee_sync
        .insert("p-home".into(), vec![sync_update.clone()]);
    collab.e2ee_recovery = Some(recovery_record.clone());

    let source = root.join("source");
    std::fs::create_dir_all(source.join("uploads")).unwrap();
    let database = source.join("database.sqlite3");
    let store = SqliteStore::open(&database).unwrap();
    store.persist_workspace(&workspace).unwrap();
    store.persist_collab(&collab).unwrap();
    drop(store);

    let bundle = root.join("bundle");
    backup_workspace(&database, &source.join("uploads"), &bundle).unwrap();
    let forbidden: Vec<&[u8]> = vec![
        b"TOP_SECRET_BAK_TITLE_91",
        b"TOP_SECRET_FILE_NAME_91.bin",
        b"TOP_SECRET_ATTACHMENT_BYTES_91",
        workspace_key.as_bytes(),
        recovery_key.as_bytes(),
    ];
    scan_bundle(&bundle, &forbidden);

    let restored = root.join("restored");
    restore_workspace(&bundle, &restored).unwrap();
    let restored_store = SqliteStore::open(restored.join("database.sqlite3")).unwrap();
    let restored_workspace = restored_store.load_workspace().unwrap().unwrap();
    let restored_collab = restored_store.load_collab().unwrap().unwrap();
    assert_eq!(
        restored_workspace.settings.content_mode,
        WorkspaceContentMode::E2ee
    );
    assert!(restored_workspace.pages.is_empty());
    let restored_page_record = restored_collab.e2ee_pages.get("p-home").unwrap();
    assert_eq!(restored_page_record.blob, page_blob);

    let recovery = restored_collab.e2ee_recovery.clone().unwrap();
    let restored_workspace_key =
        decrypt_recovery_bundle(&recovery_key, &recovery.envelope, workspace_id, "m-owner")
            .unwrap();
    assert_eq!(restored_workspace_key, workspace_key.as_bytes());
    let recovered_key = String::from_utf8(restored_workspace_key).unwrap();
    let recovered_page_key = derive_page_key(&recovered_key, workspace_id, "p-home").unwrap();
    let recovered_page = decrypt_page_content(
        &restored_page_record.blob,
        &recovered_page_key,
        workspace_id,
        "p-home",
    )
    .unwrap();
    assert_eq!(recovered_page.title, "TOP_SECRET_BAK_TITLE_91");
    let recovered_attachment = decrypt_attachment(
        &derive_attachment_key(&recovered_page_key, workspace_id, "att-1").unwrap(),
        &restored_collab
            .e2ee_attachments
            .get("att-1")
            .unwrap()
            .encrypted,
        b"sec-aad",
    )
    .unwrap();
    assert_eq!(recovered_attachment.0, metadata);
    assert_eq!(recovered_attachment.1, attachment_bytes);

    let restored_sync = restored_collab.e2ee_sync.get("p-home").unwrap();
    let mut keys = BTreeMap::new();
    keys.insert("device-sec".into(), signing_public);
    let head = verify_sync_chain(restored_sync, workspace_id, "p-home", None, &keys)
        .unwrap()
        .unwrap();
    assert_eq!(head.seq, 0);
    assert_eq!(head.entry_hash, sync_update.entry_hash);

    // Repeated tampering/wrong-key checks across envelopes and HPKE fail closed.
    let mut bad_page = page_blob.clone();
    let mut raw = BASE64.decode(&bad_page.ciphertext).unwrap();
    raw[0] ^= 0x80;
    bad_page.ciphertext = BASE64.encode(raw);
    assert!(decrypt_page_content(&bad_page, &recovered_page_key, workspace_id, "p-home").is_err());
    assert!(
        decrypt_attachment(
            &derive_attachment_key(&recovered_page_key, workspace_id, "other").unwrap(),
            &encrypted_attachment,
            b"sec-aad"
        )
        .is_err()
    );
    assert!(
        decrypt_recovery_bundle(
            &generate_recovery_key().unwrap(),
            &recovery_envelope,
            workspace_id,
            "m-owner"
        )
        .is_err()
    );
    let envelope = hpke_seal(identity.hpke_public_key(), b"secret", b"aad").unwrap();
    assert!(hpke_open(identity.private_hpke_key(), &envelope, b"wrong").is_err());
    assert!(
        hpke_open(
            DeviceIdentity::generate(workspace_id, "m-other", "d2", "Other")
                .unwrap()
                .private_hpke_key(),
            &envelope,
            b"aad"
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn e2ee_release_gate_and_residual_risks_are_documented() {
    let docs = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/e2ee.md"))
        .unwrap();
    let lower = docs.to_lowercase();
    for required in [
        "release gate",
        "openmls",
        "hpke",
        "independent",
        "cryptographic review",
        "backup",
        "recovery",
        "rollback",
        "equivocation",
        "plaintext",
        "residual",
        "not production-ready",
    ] {
        assert!(lower.contains(required), "E2EE docs missing {required}");
    }
    let index =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/index.md"))
            .unwrap();
    assert!(index.contains("docs/e2ee.md"));
}

#[cfg(feature = "desktop")]
#[test]
fn desktop_catalog_through_cli_restore_and_fresh_credentials() {
    use ion_of_notes::{
        app::{DesktopApi, build_desktop_catalog_sqlite_at, transition_local_workspace},
        credential_store::MemoryCredentialStore,
        e2ee::*,
        model::{EncryptedAttachmentInput, EncryptedE2eePageInput, PageDraft},
    };
    use std::process::Command;
    let root = common::temp_dir("desktop-recovery-drill");
    let database = root.join("catalog.sqlite3");
    let uploads = root.join("uploads");
    std::fs::create_dir(&uploads).unwrap();
    let (mut client, _, mut catalog) = build_desktop_catalog_sqlite_at(database.clone()).unwrap();
    let mut proposed = catalog.clone();
    let id = "desktop-drill";
    let mut empty = Workspace::default();
    empty.settings.id = id.into();
    empty.settings.content_mode = WorkspaceContentMode::E2ee;
    proposed.add(empty);
    transition_local_workspace(&mut client, &mut catalog, proposed, Some(&database)).unwrap();
    let credentials = MemoryCredentialStore::default();
    let setup = initialize_e2ee_workspace(&mut client, id, "m-owner", &credentials).unwrap();
    let mut page = Workspace::seed("draft").page("p-home").unwrap().clone();
    let key = derive_page_key(&setup.content_key, id, &page.id).unwrap();
    assert!(
        client
            .create_page(&PageDraft {
                title: "Rejected conventional draft".into(),
                icon: String::new(),
                parent: None
            })
            .is_err()
    );
    for (revision, title) in ["Original private title", "Updated private title"]
        .into_iter()
        .enumerate()
    {
        page.title = title.into();
        let blob = encrypt_page_content(&page, &key, id).unwrap();
        let saved = client
            .put_e2ee_page_v2(
                &page.id,
                &EncryptedE2eePageInput {
                    blob,
                    expected_revision: Some(revision as u64),
                },
            )
            .unwrap();
        assert_eq!(saved.revision, revision as u64 + 1);
    }
    let metadata = AttachmentMetadata {
        filename: "private-drill.bin".into(),
        content_type: "application/octet-stream".into(),
    };
    let bytes = b"private attachment drill";
    let attachment_key = derive_attachment_key(&key, id, "file-1").unwrap();
    let encrypted = encrypt_attachment(&attachment_key, &metadata, bytes, b"file-1").unwrap();
    client
        .put_e2ee_attachment_v2(
            "file-1",
            &EncryptedAttachmentInput {
                page_id: Some(page.id.clone()),
                encrypted,
                expected_revision: Some(0),
            },
        )
        .unwrap();
    let DesktopApi::Local(server) = client.api() else {
        panic!()
    };
    server.flush_persistence().unwrap();
    drop(client);
    let bundle = root.join("bundle");
    let restored = root.join("restored");
    let bin = env!("CARGO_BIN_EXE_ion-of-notes-server");
    assert!(
        Command::new(bin)
            .arg("--backup-workspace")
            .args([&database, &uploads, &bundle])
            .status()
            .unwrap()
            .success()
    );
    scan_bundle(
        &bundle,
        &[
            b"Original private title",
            b"Updated private title",
            b"Rejected conventional draft",
            bytes,
            metadata.filename.as_bytes(),
            setup.content_key.as_bytes(),
            setup.recovery_key.as_bytes(),
        ],
    );
    assert!(
        Command::new(bin)
            .arg("--restore-workspace")
            .args([&bundle, &restored])
            .status()
            .unwrap()
            .success()
    );
    let (mut fresh, active, _) =
        build_desktop_catalog_sqlite_at(restored.join("database.sqlite3")).unwrap();
    assert_eq!(active.settings.id, id);
    assert!(active.pages.is_empty());
    let recovered = unlock_e2ee_workspace(
        &mut fresh,
        id,
        "m-owner",
        &setup.recovery_key,
        &MemoryCredentialStore::default(),
    )
    .unwrap();
    let recovered_key = derive_page_key(&recovered.content_key, id, &page.id).unwrap();
    let pages = fresh.list_e2ee_pages_v2().unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].revision, 2);
    assert_eq!(
        decrypt_page_content(&pages[0].blob, &recovered_key, id, &page.id).unwrap(),
        page
    );
    let file = fresh.get_e2ee_attachment_v2("file-1").unwrap();
    let file_key = derive_attachment_key(&recovered_key, id, "file-1").unwrap();
    assert_eq!(
        decrypt_attachment(&file_key, &file.encrypted, b"file-1").unwrap(),
        (metadata, bytes.to_vec())
    );
    drop(fresh);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn r18_release_evidence_covers_every_finding_and_distinguishes_local_checks() {
    let model = std::fs::read_to_string("docs/e2ee.md").unwrap();
    assert!(model.contains("(r18-verification.md)"));
    let evidence = std::fs::read_to_string("docs/r18-verification.md").unwrap();
    for number in 1..=17 {
        let prefix = format!("| R18-{number:02} |");
        assert_eq!(evidence.matches(&prefix).count(), 1, "{prefix}");
    }
    for item in [
        "Production gate remains blocked",
        "Independent cryptographic review",
        "Rollout evidence",
        "smoke-recovery.sh",
        "smoke-images.sh",
    ] {
        assert!(evidence.contains(item), "{item}");
    }
}
