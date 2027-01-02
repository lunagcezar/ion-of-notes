//! Optional E2EE workspace mode, encrypted pages and local ciphertext cache (spec 606).

mod common;

use common::{data, v2_request};
use ion_of_notes::e2ee::EncryptedLocalStore;
use ion_of_notes::model::{
    DeviceIdentity, EncryptedBlob, EncryptedE2eePage, Workspace, WorkspaceContentMode,
    decrypt_page_content, derive_page_key, encrypt_page_content, generate_content_key,
};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};

#[test]
fn page_keys_are_derived_per_page_and_encrypted_pages_hide_plaintext() {
    let workspace_key = generate_content_key().unwrap();
    let other_workspace_key = generate_content_key().unwrap();
    assert_ne!(workspace_key, other_workspace_key);
    let home_key = derive_page_key(&workspace_key, "ws", "p-home").unwrap();
    let other_key = derive_page_key(&workspace_key, "ws", "p-other").unwrap();
    assert_ne!(home_key, other_key);
    assert_ne!(
        home_key,
        derive_page_key(&other_workspace_key, "ws", "p-home").unwrap()
    );
    assert_eq!(
        home_key,
        derive_page_key(&workspace_key, "ws", "p-home").unwrap()
    );

    let workspace = Workspace::seed("encrypted pages");
    let mut page = workspace.page("p-home").unwrap().clone();
    page.title = "Encrypted title with spaces — keep private".into();
    let blob = encrypt_page_content(&page, &home_key, "ws").unwrap();
    let serialized = serde_json::to_string(&blob).unwrap();
    assert!(!serialized.contains(&page.title));
    assert!(!serialized.contains("p-home"));
    assert!(!serialized.contains(&home_key));
    let opened = decrypt_page_content(&blob, &home_key, "ws", "p-home").unwrap();
    assert_eq!(opened, page);

    assert!(decrypt_page_content(&blob, &other_key, "ws", "p-home").is_err());
    assert!(decrypt_page_content(&blob, &home_key, "ws", "p-other").is_err());
    assert!(decrypt_page_content(&blob, &home_key, "other-ws", "p-home").is_err());
    let mut tampered = blob.clone();
    let mut raw = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        &tampered.ciphertext,
    )
    .unwrap();
    raw[0] ^= 0x01;
    tampered.ciphertext = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, raw);
    assert!(decrypt_page_content(&tampered, &home_key, "ws", "p-home").is_err());
    let invalid = EncryptedBlob {
        version: 1,
        nonce: "bad".into(),
        ciphertext: "bad".into(),
    };
    assert!(decrypt_page_content(&invalid, &home_key, "ws", "p-home").is_err());
    let _ = DeviceIdentity::generate("ws", "m-owner", "d", "Device");
}

#[test]
fn encrypted_local_store_persists_only_ciphertext_with_private_permissions() {
    let root = common::temp_dir("e2ee-local-store");
    let store = EncryptedLocalStore::new(&root).unwrap();
    let workspace_key = generate_content_key().unwrap();
    let page = Workspace::seed("local secret")
        .page("p-home")
        .unwrap()
        .clone();
    let key = derive_page_key(&workspace_key, "ws-local", "p-home").unwrap();
    let blob = encrypt_page_content(&page, &key, "ws-local").unwrap();
    store
        .save_page("ws-local", "p-home", 3, &blob)
        .expect("save encrypted page");

    let mut found_files = Vec::new();
    fn walk(path: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), files);
            } else {
                files.push(entry.path());
            }
        }
    }
    walk(&root, &mut found_files);
    assert!(!found_files.is_empty());
    for path in &found_files {
        let contents = std::fs::read_to_string(path).unwrap();
        assert!(
            !contents.contains(&page.title),
            "plaintext leaked into {}",
            path.display()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(path).unwrap().permissions().mode() & 0o077,
                0
            );
        }
    }
    let stored = store
        .load_page("ws-local", "p-home")
        .unwrap()
        .expect("stored encrypted page");
    assert_eq!(stored.revision, 3);
    assert_eq!(stored.blob, blob);
    assert_eq!(
        decrypt_page_content(&stored.blob, &key, "ws-local", "p-home").unwrap(),
        page
    );
    let wrong = derive_page_key(&workspace_key, "ws-local", "p-other").unwrap();
    assert!(decrypt_page_content(&stored.blob, &wrong, "ws-local", "p-home").is_err());
    assert!(store.load_page("ws-local", "p-absent").unwrap().is_none());
    assert!(store.save_page("ws-local", "../escape", 1, &blob).is_err());
    store.delete_page("ws-local", "p-home").unwrap();
    assert!(store.load_page("ws-local", "p-home").unwrap().is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn server_e2ee_mode_gates_plaintext_routes_and_stores_encrypted_pages() {
    let mut workspace = Workspace::default();
    workspace.name = "E2EE workspace".into();
    workspace.settings.id = "ws-606".into();
    let mut server = WorkspaceServer::new(workspace);
    let mode = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/mode", None));
    assert_eq!(mode.status, 200, "{}", mode.body);
    let mode_json: serde_json::Value = serde_json::from_str(&mode.body).unwrap();
    assert_eq!(mode_json["data"]["mode"], "conventional");

    let enabled = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/mode",
        Some(r#"{"mode":"e2ee"}"#.to_string()),
    ));
    assert_eq!(enabled.status, 200, "{}", enabled.body);
    let mode = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/mode", None));
    let mode_json: serde_json::Value = serde_json::from_str(&mode.body).unwrap();
    assert_eq!(mode_json["data"]["mode"], "e2ee");

    for (method, path, body) in [
        (Method::Get, "/api/v2/pages", None),
        (Method::Get, "/api/v2/search?q=secret", None),
        (Method::Get, "/api/v2/export", None),
        (
            Method::Put,
            "/api/v2/workspace",
            Some(serde_json::to_string(&Workspace::seed("plaintext")).unwrap()),
        ),
    ] {
        let response = server.handle(&v2_request(method, path, body));
        assert_eq!(response.status, 400, "{path}: {}", response.body);
        assert!(response.body.contains("encrypted"), "{}", response.body);
    }

    let workspace_key = generate_content_key().unwrap();
    let page = Workspace::seed("page source")
        .page("p-home")
        .unwrap()
        .clone();
    let page_key = derive_page_key(&workspace_key, "ws-606", "p-home").unwrap();
    let blob = encrypt_page_content(&page, &page_key, "ws-606").unwrap();
    let input = serde_json::json!({ "blob": blob });
    let response = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/pages/p-home",
        Some(input.to_string()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    assert!(!response.body.contains(&page.title));
    let stored: EncryptedE2eePage = data(&response);
    assert_eq!(stored.page_id, "p-home");
    assert_eq!(stored.revision, 1);
    assert_eq!(stored.blob, blob);

    let stale = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/pages/p-home",
        Some(serde_json::json!({ "blob": blob, "expected_revision": 0 }).to_string()),
    ));
    assert_eq!(stale.status, 409, "{}", stale.body);
    let updated = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/pages/p-home",
        Some(serde_json::json!({ "blob": blob, "expected_revision": 1 }).to_string()),
    ));
    assert_eq!(updated.status, 200, "{}", updated.body);
    let updated: EncryptedE2eePage = data(&updated);
    assert_eq!(updated.revision, 2);

    let invalid = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/pages/p-home",
        Some(
            serde_json::json!({
                "blob": { "version": 1, "nonce": "bad", "ciphertext": "bad" }
            })
            .to_string(),
        ),
    ));
    assert_eq!(invalid.status, 400, "{}", invalid.body);

    let list = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/pages", None));
    assert_eq!(list.status, 200, "{}", list.body);
    let pages: Vec<EncryptedE2eePage> = data(&list);
    assert_eq!(pages.len(), 1);
    assert!(!list.body.contains(&page.title));
    let fetched = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/pages/p-home", None));
    assert_eq!(fetched.status, 200);
    let fetched: EncryptedE2eePage = data(&fetched);
    assert_eq!(fetched.blob, blob);
    let decrypted = decrypt_page_content(&fetched.blob, &page_key, "ws-606", "p-home")
        .expect("client decrypts page");
    assert_eq!(decrypted, page);

    let switched_back = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/mode",
        Some(r#"{"mode":"conventional"}"#.to_string()),
    ));
    assert_eq!(
        switched_back.status, 400,
        "cannot switch with encrypted pages present: {}",
        switched_back.body
    );
    let deleted = server.handle(&v2_request(
        Method::Delete,
        "/api/v2/e2ee/pages/p-home",
        None,
    ));
    assert_eq!(deleted.status, 200, "{}", deleted.body);
    assert_eq!(
        server
            .handle(&v2_request(Method::Get, "/api/v2/e2ee/pages/p-home", None))
            .status,
        404
    );
    let switched_back = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/mode",
        Some(r#"{"mode":"conventional"}"#.to_string()),
    ));
    assert_eq!(switched_back.status, 200, "{}", switched_back.body);
}

#[test]
fn switching_to_e2ee_rejects_workspaces_with_plaintext_pages() {
    let mut workspace = Workspace::seed("plaintext workspace");
    workspace.settings.id = "ws-plaintext".into();
    let mut server = WorkspaceServer::new(workspace);
    let rejected = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/mode",
        Some(r#"{"mode":"e2ee"}"#.to_string()),
    ));
    assert_eq!(rejected.status, 400, "{}", rejected.body);
    assert!(rejected.body.contains("empty"));
    let mode = server.handle(&v2_request(Method::Get, "/api/v2/e2ee/mode", None));
    let mode_json: serde_json::Value = serde_json::from_str(&mode.body).unwrap();
    assert_eq!(mode_json["data"]["mode"], "conventional");
    let _ = WorkspaceContentMode::E2ee;
}

#[cfg(feature = "desktop")]
#[test]
fn encrypted_editor_rejects_conventional_writes_after_sqlite_reopen() {
    use ion_of_notes::app::{
        DesktopApi, build_desktop_catalog_sqlite_at, transition_local_workspace,
    };
    let root = common::temp_dir("encrypted-editor");
    let path = root.join("catalog.sqlite3");
    let (mut client, _, mut catalog) = build_desktop_catalog_sqlite_at(path.clone()).unwrap();
    let mut next = catalog.clone();
    let mut w = Workspace::default();
    w.settings.id = "encrypted".into();
    w.settings.content_mode = WorkspaceContentMode::E2ee;
    next.add(w.clone());
    transition_local_workspace(&mut client, &mut catalog, next, Some(&path)).unwrap();
    let draft = ion_of_notes::model::PageDraft {
        title: "private".into(),
        parent: None,
        icon: String::new(),
    };
    assert!(client.create_page(&draft).is_err());
    w.pages = Workspace::seed("private").pages;
    assert!(client.import_pages(&w.pages).is_err());
    assert!(client.replace_workspace(&w).is_err());
    let DesktopApi::Local(server) = client.api() else {
        panic!()
    };
    server.flush_persistence().unwrap();
    drop(client);
    let (_, opened, _) = build_desktop_catalog_sqlite_at(path).unwrap();
    assert_eq!(opened.settings.content_mode, WorkspaceContentMode::E2ee);
    assert!(opened.pages.is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "desktop")]
#[test]
fn catalog_recovery_survives_workspace_switch_and_reopen() {
    use ion_of_notes::{
        app::{DesktopApi, build_desktop_catalog_sqlite_at, transition_local_workspace},
        credential_store::MemoryCredentialStore,
        e2ee::*,
    };
    let root = common::temp_dir("encrypted-switch");
    let path = root.join("catalog.sqlite3");
    let (mut c, _, mut catalog) = build_desktop_catalog_sqlite_at(path.clone()).unwrap();
    let store = MemoryCredentialStore::default();
    let mut setups = Vec::new();
    for id in ["first", "second"] {
        let mut next = catalog.clone();
        let mut w = Workspace::default();
        w.settings.id = id.into();
        w.settings.content_mode = WorkspaceContentMode::E2ee;
        next.add(w);
        transition_local_workspace(&mut c, &mut catalog, next, Some(&path)).unwrap();
        setups.push(initialize_e2ee_workspace(&mut c, id, "m-owner", &store).unwrap());
        lock_e2ee_workspace(&store, id).unwrap();
    }
    let DesktopApi::Local(server) = c.api() else {
        panic!()
    };
    server.flush_persistence().unwrap();
    drop(c);
    let (mut c, _, mut catalog) = build_desktop_catalog_sqlite_at(path.clone()).unwrap();
    for (id, setup) in ["first", "second"].into_iter().zip(setups) {
        let mut next = catalog.clone();
        assert!(next.switch(id));
        transition_local_workspace(&mut c, &mut catalog, next, Some(&path)).unwrap();
        let recovered =
            unlock_e2ee_workspace(&mut c, id, "m-owner", &setup.recovery_key, &store).unwrap();
        assert_eq!(recovered.content_key, setup.content_key);
        assert_eq!(c.list_e2ee_devices_v2().unwrap().len(), 1);
    }
    drop(c);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn encrypted_conflict_draft_storage_is_private_ciphertext_and_round_trips() {
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{
        conflict_draft_credential_key, delete_conflict_draft, load_conflict_draft,
        store_conflict_draft,
    };
    use ion_of_notes::model::{Page, generate_content_key};

    let workspace = "conflict-draft-workspace";
    let member = "m-owner";
    let store = MemoryCredentialStore::default();
    let content_key = generate_content_key().unwrap();
    let page = Page::new("encrypted-page", "Secret conflict title", "");
    store_conflict_draft(&store, &content_key, workspace, member, &page, 7).unwrap();
    let key = conflict_draft_credential_key(workspace, member, &page.id);
    let payload = store
        .get_private_blob(&key)
        .unwrap()
        .expect("draft blob stored privately");
    assert!(
        !payload.contains("Secret conflict title"),
        "durable conflict draft must contain ciphertext only: {payload}"
    );
    let (loaded, revision) = load_conflict_draft(&store, &content_key, workspace, member, &page.id)
        .unwrap()
        .expect("draft reloads");
    assert_eq!(loaded, page);
    assert_eq!(revision, 7);

    store.set_private_blob(&key, "corrupt").unwrap();
    assert!(
        load_conflict_draft(&store, &content_key, workspace, member, &page.id).is_err(),
        "corrupt ciphertext metadata must not restore silently"
    );
    delete_conflict_draft(&store, workspace, member, &page.id).unwrap();
    assert!(
        load_conflict_draft(&store, &content_key, workspace, member, &page.id)
            .unwrap()
            .is_none()
    );
}

#[test]
fn mls_recipient_without_workspace_key_uses_device_local_draft_key() {
    use ion_of_notes::credential_store::{CredentialStore, MemoryCredentialStore};
    use ion_of_notes::e2ee::{
        delete_conflict_draft, delete_local_draft_key, load_conflict_draft,
        load_or_create_local_draft_key, store_conflict_draft,
    };
    use ion_of_notes::model::{Page, generate_content_key};

    let store = MemoryCredentialStore::default();
    let workspace = "shared-mls-workspace";
    let member = "m-recipient";
    let device = "tablet-recipient";
    let local_key = load_or_create_local_draft_key(&store, workspace, member, device).unwrap();
    assert!(
        store
            .get("ion-e2ee-workspace:shared-mls-workspace")
            .unwrap()
            .is_none(),
        "recipient has no workspace content key"
    );
    assert_eq!(
        load_or_create_local_draft_key(&store, workspace, member, device).unwrap(),
        local_key,
        "local draft key is stable across resumes"
    );
    let page = Page::new("shared-page", "Recipient conflict draft", "");
    store_conflict_draft(&store, &local_key, workspace, member, &page, 4).unwrap();
    let (loaded, revision) = load_conflict_draft(&store, &local_key, workspace, member, &page.id)
        .unwrap()
        .expect("draft decrypts with local device key");
    assert_eq!(loaded, page);
    assert_eq!(revision, 4);
    assert!(
        load_conflict_draft(
            &store,
            &generate_content_key().unwrap(),
            workspace,
            member,
            &page.id
        )
        .is_err(),
        "other keys cannot decrypt the recipient draft"
    );
    delete_conflict_draft(&store, workspace, member, &page.id).unwrap();
    delete_local_draft_key(&store, workspace, member, device).unwrap();
    let replacement = load_or_create_local_draft_key(&store, workspace, member, device).unwrap();
    assert_ne!(replacement, local_key);
}
