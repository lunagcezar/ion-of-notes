//! E2EE sharing, MLS group membership, revocation and key rotation tests (spec 608).

mod common;

use common::data;
use ion_of_notes::auth::{Account, AuthStore, MemoryAuthStore, SessionResponse, hash_password};
use ion_of_notes::collab::{Access, CollabState, Member, Role, Share};
use ion_of_notes::model::{
    AttachmentMetadata, DeviceIdentity, EncryptedAttachmentInput, EncryptedE2eePageInput,
    MlsDevice, MlsProcessed, Workspace, WorkspaceContentMode, derive_attachment_key,
    derive_page_key, encrypt_attachment, encrypt_page_content, generate_content_key, now_iso,
};
use ion_of_notes::server::{
    API_VERSION, ApiRequest, Envelope, Method, RequestTransport, WorkspaceServer,
};
use ion_of_notes::store::{NoCollabStore, NoStore};

fn keypairs(workspace: &str, page: &str) -> (String, String) {
    let workspace_key = generate_content_key().unwrap();
    let page_key = derive_page_key(&workspace_key, workspace, page).unwrap();
    (workspace_key, page_key)
}

#[test]
fn mls_page_group_shares_rotates_keys_on_add_and_revokes_removed_member() {
    let alice_identity =
        DeviceIdentity::generate("ws-mls", "m-alice", "device-a", "Laptop").unwrap();
    let bob_identity = DeviceIdentity::generate("ws-mls", "m-bob", "device-b", "Phone").unwrap();
    let charlie_identity =
        DeviceIdentity::generate("ws-mls", "m-charlie", "device-c", "Tablet").unwrap();
    let mut alice = MlsDevice::new(alice_identity);
    let mut bob = MlsDevice::new(bob_identity);
    let mut charlie = MlsDevice::new(charlie_identity);

    alice
        .create_page_group("ws-mls", "p-shared")
        .expect("alice creates page group");
    assert_eq!(alice.page_epoch("p-shared").unwrap(), 0);
    let epoch_zero_key = alice.export_page_key("ws-mls", "p-shared").unwrap();
    assert!(!epoch_zero_key.is_empty());

    let bob_key_package = bob.generate_key_package().unwrap();
    let add_bob = alice
        .add_device_to_page("ws-mls", "p-shared", &bob_key_package)
        .expect("add bob");
    assert!(!add_bob.commit.is_empty());
    assert!(!add_bob.welcome.is_empty());
    bob.join_page_group("ws-mls", "p-shared", &add_bob)
        .expect("bob joins");
    assert_eq!(
        alice.epoch_key("ws-mls", "p-shared").unwrap(),
        bob.epoch_key("ws-mls", "p-shared").unwrap()
    );
    assert_eq!(alice.page_epoch("p-shared").unwrap(), 1);
    assert_eq!(bob.page_epoch("p-shared").unwrap(), 1);
    assert_ne!(
        epoch_zero_key,
        alice.export_page_key("ws-mls", "p-shared").unwrap()
    );
    assert_eq!(
        alice.page_credentials("p-shared").unwrap(),
        vec!["m-alice:device-a".to_string(), "m-bob:device-b".to_string()]
    );

    let message = alice
        .encrypt_page_message("p-shared", b"encrypted update from alice")
        .unwrap();
    assert!(!message.contains("encrypted update"));
    assert_eq!(
        bob.decrypt_page_message("ws-mls", "p-shared", &message)
            .unwrap(),
        b"encrypted update from alice"
    );

    let old_epoch_key = alice.export_page_key("ws-mls", "p-shared").unwrap();
    let charlie_key_package = charlie.generate_key_package().unwrap();
    let add_charlie = alice
        .add_device_to_page("ws-mls", "p-shared", &charlie_key_package)
        .expect("add charlie");
    assert_eq!(
        bob.process_page_message("ws-mls", "p-shared", &add_charlie.commit)
            .unwrap(),
        MlsProcessed::Commit
    );
    charlie
        .join_page_group("ws-mls", "p-shared", &add_charlie)
        .expect("charlie joins");
    let new_epoch_key = alice.export_page_key("ws-mls", "p-shared").unwrap();
    assert_ne!(old_epoch_key, new_epoch_key);
    assert_eq!(
        new_epoch_key,
        bob.export_page_key("ws-mls", "p-shared").unwrap()
    );
    assert_eq!(
        new_epoch_key,
        charlie.export_page_key("ws-mls", "p-shared").unwrap()
    );
    let message_for_all = alice
        .encrypt_page_message("p-shared", b"to bob and charlie")
        .unwrap();
    assert_eq!(
        bob.decrypt_page_message("ws-mls", "p-shared", &message_for_all)
            .unwrap(),
        b"to bob and charlie"
    );
    assert_eq!(
        charlie
            .decrypt_page_message("ws-mls", "p-shared", &message_for_all)
            .unwrap(),
        b"to bob and charlie"
    );

    let before_remove = alice.export_page_key("ws-mls", "p-shared").unwrap();
    let remove_commit = alice
        .remove_member_from_page("ws-mls", "p-shared", "m-charlie", "device-c")
        .expect("remove charlie");
    assert_eq!(
        bob.process_page_message("ws-mls", "p-shared", &remove_commit)
            .unwrap(),
        MlsProcessed::Commit
    );
    let after_remove = alice.export_page_key("ws-mls", "p-shared").unwrap();
    assert_ne!(before_remove, after_remove);
    assert_eq!(
        after_remove,
        bob.export_page_key("ws-mls", "p-shared").unwrap()
    );
    let only_members = alice
        .encrypt_page_message("p-shared", b"after revocation")
        .unwrap();
    assert_eq!(
        bob.decrypt_page_message("ws-mls", "p-shared", &only_members)
            .unwrap(),
        b"after revocation"
    );
    assert!(
        charlie
            .decrypt_page_message("ws-mls", "p-shared", &only_members)
            .is_err()
    );
    assert_eq!(
        alice.page_credentials("p-shared").unwrap(),
        vec!["m-alice:device-a".to_string(), "m-bob:device-b".to_string()]
    );
}

#[test]
fn mls_group_rejects_wrong_page_and_non_member_cannot_decrypt() {
    let alice = DeviceIdentity::generate("ws-mls2", "m-alice", "device-a", "Laptop").unwrap();
    let bob = DeviceIdentity::generate("ws-mls2", "m-bob", "device-b", "Phone").unwrap();
    let mut alice = MlsDevice::new(alice);
    let mut bob = MlsDevice::new(bob);
    alice.create_page_group("ws-mls2", "p-one").unwrap();
    let key_package = bob.generate_key_package().unwrap();
    let add = alice
        .add_device_to_page("ws-mls2", "p-one", &key_package)
        .unwrap();
    bob.join_page_group("ws-mls2", "p-one", &add).unwrap();
    assert!(
        bob.join_page_group("ws-mls2", "p-two", &add).is_err(),
        "welcome for p-one must not join p-two"
    );
    let message = alice
        .encrypt_page_message("p-one", b"only page one")
        .unwrap();
    assert!(
        bob.decrypt_page_message("ws-mls2", "p-two", &message)
            .is_err()
    );
    assert_eq!(
        bob.decrypt_page_message("ws-mls2", "p-one", &message)
            .unwrap(),
        b"only page one"
    );
    assert!(alice.create_page_group("ws-mls2", "p-one").is_err());
    let removed = alice
        .remove_member_from_page("ws-mls2", "p-one", "m-bob", "device-b")
        .unwrap();
    bob.process_page_message("ws-mls2", "p-one", &removed)
        .unwrap();
    assert!(!bob.is_active("p-one"));
    assert!(bob.encrypt_page_message("p-one", b"should fail").is_err());
}

fn account(member: &ion_of_notes::collab::Member) -> Account {
    Account {
        id: format!("account-{}", member.id),
        member_id: member.id.clone(),
        email: member.email.to_lowercase(),
        password_hash: hash_password("secret").expect("hash"),
        created_at: now_iso(),
    }
}

fn sharing_server() -> WorkspaceServer {
    let mut workspace = Workspace::default();
    workspace.name = "E2EE sharing".into();
    workspace.settings.id = "ws-sharing".into();
    workspace.settings.content_mode = WorkspaceContentMode::E2ee;
    let mut collab = CollabState::new();
    collab.shares.clear();
    collab.members.push(Member::new(
        "m-editor",
        "Morgan Editor",
        "editor@workspace.local",
        Role::Member,
    ));
    collab.shares.push(Share {
        page_id: "p-home".into(),
        subject: "m-editor".into(),
        access: Access::View,
    });
    let store = MemoryAuthStore::default();
    for member in &collab.members {
        store.upsert_account(&account(member)).unwrap();
    }
    WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, NoCollabStore, store)
}

fn login(server: &mut WorkspaceServer, email: &str) -> String {
    let body = serde_json::json!({ "email": email, "password": "secret" }).to_string();
    let request = ApiRequest::new(Method::Post, "/api/v2/auth/login", Some(body))
        .with_header("ion-of-notes-version", API_VERSION);
    let response = server.handle(&request);
    assert_eq!(response.status, 200, "{}", response.body);
    let envelope: Envelope<SessionResponse> = serde_json::from_str(&response.body).unwrap();
    envelope.data.expect("session").token
}

fn v2_auth(token: &str, method: Method, path: &str, body: Option<String>) -> ApiRequest {
    ApiRequest::new(method, path, body)
        .with_header("ion-of-notes-version", API_VERSION)
        .with_header("authorization", format!("Bearer {token}"))
}

#[test]
fn e2ee_page_and_attachment_access_follow_page_shares_and_revocation() {
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let guest = login(&mut server, "editor@workspace.local");
    let (workspace_key, page_key) = keypairs("ws-sharing", "p-home");
    let page = Workspace::seed("source").page("p-home").unwrap().clone();
    let blob = encrypt_page_content(&page, &page_key, "ws-sharing").unwrap();
    let page_input = EncryptedE2eePageInput {
        blob: blob.clone(),
        expected_revision: None,
    };
    let created = server.handle(&v2_auth(
        &owner,
        Method::Put,
        "/api/v2/e2ee/pages/p-home",
        Some(serde_json::to_string(&page_input).unwrap()),
    ));
    assert_eq!(created.status, 200, "{}", created.body);
    assert_eq!(
        server
            .handle(&v2_auth(
                &guest,
                Method::Get,
                "/api/v2/e2ee/pages/p-home",
                None
            ))
            .status,
        200
    );
    let guest_write = server.handle(&v2_auth(
        &guest,
        Method::Put,
        "/api/v2/e2ee/pages/p-home",
        Some(
            serde_json::to_string(&EncryptedE2eePageInput {
                blob: blob.clone(),
                expected_revision: None,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(guest_write.status, 403, "{}", guest_write.body);
    let grant = server.handle(&v2_auth(
        &owner,
        Method::Put,
        "/api/v2/shares",
        Some(
            serde_json::to_string(&Share {
                page_id: "p-home".into(),
                subject: "m-editor".into(),
                access: Access::Edit,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(grant.status, 200, "{}", grant.body);
    let guest_write = server.handle(&v2_auth(
        &guest,
        Method::Put,
        "/api/v2/e2ee/pages/p-home",
        Some(
            serde_json::to_string(&EncryptedE2eePageInput {
                blob: blob.clone(),
                expected_revision: None,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(guest_write.status, 200, "{}", guest_write.body);
    let stored: ion_of_notes::model::EncryptedE2eePage = data(&guest_write);
    assert_eq!(stored.revision, 2);

    let attachment_key = derive_attachment_key(&page_key, "ws-sharing", "att-1").unwrap();
    let attachment = encrypt_attachment(
        &attachment_key,
        &AttachmentMetadata {
            filename: "secret.png".into(),
            content_type: "image/png".into(),
        },
        b"attachment bytes",
        b"acl-aad",
    )
    .unwrap();
    let attachment_input = EncryptedAttachmentInput {
        page_id: Some("p-home".into()),
        encrypted: attachment.clone(),
        expected_revision: None,
    };
    let attachment_created = server.handle(&v2_auth(
        &guest,
        Method::Put,
        "/api/v2/e2ee/attachments/att-1",
        Some(serde_json::to_string(&attachment_input).unwrap()),
    ));
    assert_eq!(
        attachment_created.status, 200,
        "{}",
        attachment_created.body
    );
    assert_eq!(
        server
            .handle(&v2_auth(
                &guest,
                Method::Get,
                "/api/v2/e2ee/attachments/att-1/chunks/0",
                None,
            ))
            .status,
        200
    );

    let revoke = server.handle(&v2_auth(
        &owner,
        Method::Put,
        "/api/v2/shares",
        Some(
            serde_json::to_string(&Share {
                page_id: "p-home".into(),
                subject: "m-editor".into(),
                access: Access::None,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(revoke.status, 200, "{}", revoke.body);
    assert_eq!(
        server
            .handle(&v2_auth(
                &guest,
                Method::Get,
                "/api/v2/e2ee/pages/p-home",
                None
            ))
            .status,
        403
    );
    assert_eq!(
        server
            .handle(&v2_auth(
                &guest,
                Method::Get,
                "/api/v2/e2ee/attachments/att-1/chunks/0",
                None,
            ))
            .status,
        403
    );
    let list = server.handle(&v2_auth(&guest, Method::Get, "/api/v2/e2ee/pages", None));
    assert_eq!(list.status, 200);
    let pages: Vec<ion_of_notes::model::EncryptedE2eePage> = data(&list);
    assert!(pages.is_empty());
    let _ = workspace_key;
}

#[test]
fn mls_checkpoint_preserves_pending_welcome_and_current_group_across_reopen() {
    use ion_of_notes::credential_store::FileCredentialStore;
    use ion_of_notes::e2ee::{load_mls_device, store_mls_device};

    let dir = common::temp_dir("mls-device");
    let mut owner = MlsDevice::new(
        DeviceIdentity::generate("ws-checkpoint", "m-owner", "owner-laptop", "Laptop").unwrap(),
    );
    let recipient_identity =
        DeviceIdentity::generate("ws-checkpoint", "m-reader", "reader-phone", "Phone").unwrap();
    let recipient_serialized = serde_json::to_string(&recipient_identity).unwrap();
    let mut recipient = MlsDevice::new(recipient_identity);
    owner.create_page_group("ws-checkpoint", "page").unwrap();
    let package = recipient.generate_key_package().unwrap();
    {
        let store = FileCredentialStore::new(dir.join("credentials.json"));
        store_mls_device(&store, &recipient).unwrap();
    }
    drop(recipient);

    let store = FileCredentialStore::new(dir.join("credentials.json"));
    let welcome = owner
        .add_device_to_page("ws-checkpoint", "page", &package)
        .unwrap();
    recipient =
        load_mls_device(&store, serde_json::from_str(&recipient_serialized).unwrap()).unwrap();
    recipient
        .join_page_group("ws-checkpoint", "page", &welcome)
        .unwrap();
    store_mls_device(&store, &recipient).unwrap();
    let mut reopened =
        load_mls_device(&store, serde_json::from_str(&recipient_serialized).unwrap()).unwrap();
    assert_eq!(
        owner.epoch_key("ws-checkpoint", "page").unwrap(),
        reopened.epoch_key("ws-checkpoint", "page").unwrap()
    );

    let impostor =
        DeviceIdentity::generate("ws-checkpoint", "m-reader", "reader-phone", "Phone").unwrap();
    assert!(load_mls_device(&store, impostor).is_err());
    let removal = owner
        .remove_member_from_page("ws-checkpoint", "page", "m-reader", "reader-phone")
        .unwrap();
    reopened
        .process_page_message("ws-checkpoint", "page", &removal)
        .unwrap();
    assert!(!reopened.is_active("page"));
    assert!(reopened.epoch_key("ws-checkpoint", "page").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mls_key_package_matches_the_enrolled_signing_key_and_device() {
    use ion_of_notes::model::{DeviceRecord, validate_mls_key_package};
    let identity =
        |device| DeviceIdentity::generate("ws-packages", "m-reader", device, "Reader").unwrap();
    let reader = MlsDevice::new(identity("reader-device"));
    let input = reader.identity().enrollment(None).unwrap();
    let record = DeviceRecord {
        workspace_id: "ws-packages".into(),
        member_id: "m-reader".into(),
        device_id: input.device_id,
        signing_key: input.signing_key,
        hpke_key: input.hpke_key,
        label: input.label,
        self_signature: input.self_signature,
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
    let valid = reader.generate_key_package().unwrap();
    assert_eq!(
        validate_mls_key_package(&record, &valid).unwrap(),
        validate_mls_key_package(&record, &valid).unwrap()
    );
    for other in [identity("reader-device"), identity("other-device")] {
        let wrong = MlsDevice::new(other).generate_key_package().unwrap();
        assert!(validate_mls_key_package(&record, &wrong).is_err());
    }
}
