//! Encrypted CRDT sync log and rollback/equivocation tests (spec 609).

mod common;

use std::collections::BTreeMap;

use ion_of_notes::e2ee::EncryptedLocalStore;
use ion_of_notes::model::{
    DeviceIdentity, MlsDevice, SyncHead, check_sync_head, create_sync_update, detect_equivocation,
    generate_content_key, verify_sync_chain, verify_sync_update,
};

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
