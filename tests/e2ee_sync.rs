//! Encrypted CRDT sync log and rollback/equivocation tests (spec 609).

mod common;

use std::collections::BTreeMap;

use common::data;
use ion_of_notes::e2ee::EncryptedLocalStore;
use ion_of_notes::model::{
    DeviceIdentity, EncryptedSyncPage, MlsDevice, SyncHead, Workspace, check_sync_head,
    create_sync_update, detect_equivocation, generate_content_key, verify_sync_chain,
    verify_sync_update,
};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};

use common::v2_request;

#[test]
fn signed_hash_chain_verifies_and_detects_rollback_equivocation_and_tampering() {
    let mut alice = MlsDevice::new(
        DeviceIdentity::generate("ws-sync", "m-alice", "device-a", "Laptop").unwrap(),
    );
    let mut bob =
        MlsDevice::new(DeviceIdentity::generate("ws-sync", "m-bob", "device-b", "Phone").unwrap());
    alice.create_page_group("ws-sync", "p-sync").unwrap();
    let kp = bob.generate_key_package().unwrap();
    let add = alice.add_device_to_page("ws-sync", "p-sync", &kp).unwrap();
    bob.join_page_group("ws-sync", "p-sync", &add).unwrap();

    let payload0 = alice
        .encrypt_page_message("p-sync", b"crdt update zero")
        .unwrap();
    let update0 =
        create_sync_update(alice.identity(), "ws-sync", "p-sync", 0, 1, &payload0, "").unwrap();
    verify_sync_update(
        &update0,
        "ws-sync",
        &alice.identity().signing_public_key().unwrap(),
    )
    .unwrap();
    let payload1 = alice
        .encrypt_page_message("p-sync", b"crdt update one")
        .unwrap();
    let update1 = create_sync_update(
        alice.identity(),
        "ws-sync",
        "p-sync",
        1,
        1,
        &payload1,
        &update0.entry_hash,
    )
    .unwrap();
    let mut keys = BTreeMap::new();
    keys.insert(
        "device-a".to_string(),
        alice.identity().signing_public_key().unwrap(),
    );
    let head = verify_sync_chain(
        &[update0.clone(), update1.clone()],
        "ws-sync",
        "p-sync",
        None,
        &keys,
    )
    .unwrap()
    .expect("head");
    assert_eq!(head.seq, 1);
    assert_eq!(head.entry_hash, update1.entry_hash);
    assert_eq!(
        bob.decrypt_page_message("ws-sync", "p-sync", &update1.payload)
            .unwrap(),
        b"crdt update one"
    );
    let expected_start = SyncHead {
        workspace_id: "ws-sync".into(),
        page_id: "p-sync".into(),
        seq: 0,
        entry_hash: update0.entry_hash.clone(),
    };
    let resumed = verify_sync_chain(
        std::slice::from_ref(&update1),
        "ws-sync",
        "p-sync",
        Some(&expected_start),
        &keys,
    )
    .unwrap()
    .unwrap();
    assert_eq!(resumed, head);

    let mut tampered = update1.clone();
    tampered.payload = payload0.clone();
    assert!(verify_sync_update(&tampered, "ws-sync", &keys["device-a"]).is_err());
    assert!(
        verify_sync_chain(
            &[update0.clone(), tampered],
            "ws-sync",
            "p-sync",
            None,
            &keys
        )
        .is_err()
    );
    let mut wrong_previous = update1.clone();
    wrong_previous.previous_hash = "wrong".into();
    assert!(verify_sync_update(&wrong_previous, "ws-sync", &keys["device-a"]).is_err());
    let mut wrong_page = update1.clone();
    wrong_page.page_id = "p-other".into();
    assert!(verify_sync_update(&wrong_page, "ws-sync", &keys["device-a"]).is_err());
    let mut forged_signature = update1.clone();
    forged_signature.signature = update0.signature.clone();
    assert!(verify_sync_update(&forged_signature, "ws-sync", &keys["device-a"]).is_err());
    let wrong_key = DeviceIdentity::generate("ws-sync", "m-evil", "device-evil", "Evil")
        .unwrap()
        .signing_public_key()
        .unwrap();
    assert!(verify_sync_update(&update1, "ws-sync", &wrong_key).is_err());

    let mut gap = update1.clone();
    gap.seq = 2;
    let mut gap_previous = gap.clone();
    gap_previous.entry_hash = "ignored".into();
    // Still rejected because seq 0 -> 2 is a gap.
    assert!(verify_sync_chain(&[update0.clone(), gap], "ws-sync", "p-sync", None, &keys).is_err());

    let rolled_back = SyncHead {
        workspace_id: "ws-sync".into(),
        page_id: "p-sync".into(),
        seq: 0,
        entry_hash: update0.entry_hash.clone(),
    };
    assert!(check_sync_head(&head, &rolled_back).is_err());
    let equivocated = SyncHead {
        workspace_id: "ws-sync".into(),
        page_id: "p-sync".into(),
        seq: head.seq,
        entry_hash: "different".into(),
    };
    assert!(check_sync_head(&head, &equivocated).is_err());
    assert!(detect_equivocation(&head, &equivocated).is_err());
    assert!(detect_equivocation(&head, &rolled_back).is_ok());
    assert!(check_sync_head(&head, &head).is_ok());

    let root = common::temp_dir("e2ee-sync-head");
    let store = EncryptedLocalStore::new(&root).unwrap();
    store.save_sync_head(&head).unwrap();
    assert_eq!(
        store.load_sync_head("ws-sync", "p-sync").unwrap(),
        Some(head)
    );
    assert!(store.load_sync_head("other", "p-sync").is_err());
    store.delete_sync_head("ws-sync", "p-sync").unwrap();
    assert!(store.load_sync_head("ws-sync", "p-sync").unwrap().is_none());
    let _ = std::fs::remove_dir_all(root);
    let _ = generate_content_key().unwrap();
}

#[test]
fn server_appends_encrypted_sync_chain_with_cursor_conflicts_and_device_checks() {
    let mut workspace = Workspace::default();
    workspace.name = "E2EE sync".into();
    workspace.settings.id = "ws-sync-server".into();
    let mut server = WorkspaceServer::new(workspace);
    let enabled = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/mode",
        Some(r#"{"mode":"e2ee"}"#.to_string()),
    ));
    assert_eq!(enabled.status, 200, "{}", enabled.body);

    let alice_identity =
        DeviceIdentity::generate("ws-sync-server", "m-owner", "device-a", "Laptop").unwrap();
    let alice_public = alice_identity.signing_public_key().unwrap();
    let enrollment = alice_identity.enrollment(None).unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&enrollment).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);

    let update0 = create_sync_update(
        &alice_identity,
        "ws-sync-server",
        "p-home",
        0,
        1,
        "Y2lwaGVydGV4dC0w",
        "",
    )
    .unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/pages/p-home/sync",
        Some(serde_json::to_string(&update0).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let update1 = create_sync_update(
        &alice_identity,
        "ws-sync-server",
        "p-home",
        1,
        1,
        "Y2lwaGVydGV4dC0x",
        &update0.entry_hash,
    )
    .unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/pages/p-home/sync",
        Some(serde_json::to_string(&update1).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);

    let list = server.handle(&v2_request(
        Method::Get,
        "/api/v2/e2ee/pages/p-home/sync",
        None,
    ));
    assert_eq!(list.status, 200, "{}", list.body);
    let page: EncryptedSyncPage = data(&list);
    assert_eq!(page.entries.len(), 2);
    assert_eq!(page.entries[0].entry_hash, update0.entry_hash);
    assert_eq!(page.entries[1].entry_hash, update1.entry_hash);
    assert_eq!(page.head.as_ref().unwrap().seq, 1);
    assert_eq!(page.head.as_ref().unwrap().entry_hash, update1.entry_hash);

    let since = server.handle(&v2_request(
        Method::Get,
        "/api/v2/e2ee/pages/p-home/sync?since=1",
        None,
    ));
    assert_eq!(since.status, 200, "{}", since.body);
    let page: EncryptedSyncPage = data(&since);
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].seq, 1);

    let conflict = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/pages/p-home/sync",
        Some(serde_json::to_string(&update1).unwrap()),
    ));
    assert_eq!(conflict.status, 409, "{}", conflict.body);

    let mut bad_previous = update1.clone();
    bad_previous.previous_hash = "wrong".into();
    bad_previous.seq = 2;
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/pages/p-home/sync",
        Some(serde_json::to_string(&bad_previous).unwrap()),
    ));
    assert_eq!(response.status, 400, "{}", response.body);

    let mut tampered = update1.clone();
    tampered.seq = 2;
    tampered.previous_hash = update1.entry_hash.clone();
    tampered.payload = "dGFtcGVyZWQ=".into();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/pages/p-home/sync",
        Some(serde_json::to_string(&tampered).unwrap()),
    ));
    assert_eq!(response.status, 400, "{}", response.body);

    // A second device requires approval from the active first device.
    let bob_identity =
        DeviceIdentity::generate("ws-sync-server", "m-owner", "device-b", "Phone").unwrap();
    let bob_enrollment = bob_identity.enrollment(Some(&alice_identity)).unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&bob_enrollment).unwrap()),
    ));
    assert_eq!(response.status, 201, "{}", response.body);
    let revoke_payload = ion_of_notes::model::device_revocation_payload(
        "ws-sync-server",
        "m-owner",
        "device-a",
        "device-b",
    );
    let signature = bob_identity.sign(&revoke_payload).unwrap();
    let revocation = ion_of_notes::model::DeviceRevocationInput {
        signed_by: "device-b".into(),
        signature,
    };
    let revoked = server.handle(&v2_request(
        Method::Delete,
        "/api/v2/e2ee/devices/device-a",
        Some(serde_json::to_string(&revocation).unwrap()),
    ));
    assert_eq!(revoked.status, 200, "{}", revoked.body);
    let from_revoked = create_sync_update(
        &alice_identity,
        "ws-sync-server",
        "p-home",
        2,
        1,
        "Y2lwaGVydGV4dC0y",
        &update1.entry_hash,
    )
    .unwrap();
    let response = server.handle(&v2_request(
        Method::Post,
        "/api/v2/e2ee/pages/p-home/sync",
        Some(serde_json::to_string(&from_revoked).unwrap()),
    ));
    assert_eq!(response.status, 400, "{}", response.body);
    let _ = alice_public;
}
