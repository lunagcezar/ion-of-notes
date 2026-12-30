//! E2EE sharing, MLS group membership, revocation and key rotation tests (spec 608).

mod common;

use common::data;
use ion_of_notes::auth::{Account, AuthStore, MemoryAuthStore, SessionResponse, hash_password};
use ion_of_notes::collab::{Access, CollabState, Member, Role, Share};
use ion_of_notes::model::{
    DeviceIdentity, EncryptedE2eePageInput, MlsDevice, MlsProcessed, Workspace,
    WorkspaceContentMode, derive_page_key, encrypt_page_content, generate_content_key, now_iso,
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
    sharing_server_with_store(NoCollabStore)
}

fn sharing_server_with_store(
    store: impl ion_of_notes::store::CollabStore + 'static,
) -> WorkspaceServer {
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
    let auth = MemoryAuthStore::default();
    for member in &collab.members {
        auth.upsert_account(&account(member)).unwrap();
    }
    WorkspaceServer::with_stores_and_auth(workspace, collab, NoStore, store, auth)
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
    let list = server.handle(&v2_auth(&guest, Method::Get, "/api/v2/e2ee/pages", None));
    assert_eq!(list.status, 200);
    let pages: Vec<ion_of_notes::model::EncryptedE2eePage> = data(&list);
    assert!(pages.is_empty());
    let _ = workspace_key;
}

#[test]
fn mls_history_retention_marks_stale_device_for_recovery_and_readmits_it() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::sharing::{EncryptedPageState, PermissionChange, SharingSession};
    use ion_of_notes::e2ee::{initialize_e2ee_workspace, load_active_device_identity};
    use ion_of_notes::server::ApiResponse;

    const WORKSPACE: &str = "ws-sharing";
    const PAGE: &str = "p-home";
    let mut server = sharing_server();
    server.configure_rate_limits(10_000, 10_000, std::time::Duration::from_secs(60));
    let owner = login(&mut server, "owner@workspace.local");
    let editor = login(&mut server, "editor@workspace.local");
    let owner_store = MemoryCredentialStore::default();
    let editor_store = MemoryCredentialStore::default();
    let mut client = Client::with_token(server, owner.clone());
    let setup = initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let page = Workspace::seed("Retention").page(PAGE).unwrap().clone();
    let key = derive_page_key(&setup.content_key, WORKSPACE, PAGE).unwrap();
    client
        .put_e2ee_page_v2(
            PAGE,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), editor.clone());
    SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .enable()
        .unwrap();
    let recipient_device = load_active_device_identity(&editor_store, WORKSPACE, "m-editor")
        .unwrap()
        .unwrap()
        .device_id;
    let mut client = Client::with_token(client.into_inner(), owner.clone());
    let mut manager = SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner");
    let mut revision = manager
        .set_permission(
            &page,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap()
        .page
        .revision;
    for _ in 0..66 {
        let rotated = manager
            .set_permission(&page, revision, PermissionChange::Reconcile)
            .expect("rotate page history");
        revision = rotated.page.revision;
    }
    let shared = client.list_mls_pages_v2().unwrap();
    assert_eq!(shared[0].group.transitions.len(), 64);
    assert!(shared[0].group.history_floor > 1);

    let mut client = Client::with_token(client.into_inner(), editor.clone());
    let catalog = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .refresh()
        .expect("stale page is isolated");
    assert!(catalog.pages.is_empty());
    assert_eq!(catalog.issues.len(), 1);
    assert_eq!(
        catalog.issues[0].state,
        EncryptedPageState::RecoveryRequired
    );
    assert!(
        catalog.issues[0].message.contains("history was pruned")
            || catalog.issues[0].message.contains("discontinuous")
            || catalog.issues[0].message.contains("stale or incomplete"),
        "unexpected issue: {}",
        catalog.issues[0].message
    );

    let mut client = Client::with_token(client.into_inner(), owner.clone());
    let (recovered_page, recovered) =
        SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
            .recover_device_page(PAGE, &recipient_device)
            .expect("explicit device recovery");
    assert!(recovered.group.devices.contains(&recipient_device));
    assert_eq!(recovered_page.title, page.title);

    let mut client = Client::with_token(client.into_inner(), editor);
    let mut reader = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor");
    let catalog = reader.refresh().expect("readmitted device catches up");
    assert!(catalog.issues.is_empty());
    assert_eq!(catalog.pages.len(), 1);
    assert_eq!(catalog.pages[0].page, page);
    assert_eq!(catalog.pages[0].shared.group.epoch, recovered.group.epoch);
    let mut edited = catalog.pages[0].page.clone();
    edited.title = "Edited after history recovery".into();
    let saved = reader
        .save(&edited, recovered.page.revision, recovered.group.epoch)
        .expect("save after recovery");
    assert_eq!(saved.page.revision, recovered.page.revision + 1);

    struct CountingMls {
        server: WorkspaceServer,
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }
    impl RequestTransport for CountingMls {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            if request.method == Method::Get && request.path == "/api/v2/e2ee/mls/pages" {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            self.server.handle(request)
        }
    }
    let token = client.token().unwrap().to_string();
    let shared = client.list_mls_pages_v2().unwrap();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut client = Client::with_token(
        CountingMls {
            server: client.into_inner(),
            calls: calls.clone(),
        },
        token,
    );
    let catalog = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .refresh_changed(shared)
        .expect("changed MLS page opens incrementally");
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "incremental MLS update must not list all shared pages"
    );
    assert_eq!(catalog.pages.len(), 1);
    assert_eq!(catalog.pages[0].page.title, "Edited after history recovery");
}

#[test]
fn encrypted_catalog_snapshot_pairs_pages_with_matching_cursor() {
    use ion_of_notes::e2ee::catalog::{EncryptedCatalogDelta, EncryptedCatalogSnapshot};

    const WORKSPACE: &str = "ws-sharing";
    const PAGE: &str = "p-home";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let page = Workspace::seed("snapshot").page(PAGE).unwrap().clone();
    let (_, key) = keypairs(WORKSPACE, PAGE);
    let put = |title: &str, expected: Option<u64>| {
        let mut next = page.clone();
        next.title = title.into();
        serde_json::to_string(&EncryptedE2eePageInput {
            blob: encrypt_page_content(&next, &key, WORKSPACE).unwrap(),
            expected_revision: expected,
        })
        .unwrap()
    };
    assert_eq!(
        server
            .handle(&v2_auth(
                &owner,
                Method::Put,
                "/api/v2/e2ee/pages/p-home",
                Some(put("Initial snapshot title", Some(0))),
            ))
            .status,
        200
    );
    let snapshot_response = server.handle(&v2_auth(
        &owner,
        Method::Get,
        "/api/v2/e2ee/catalog/snapshot",
        None,
    ));
    assert_eq!(snapshot_response.status, 200, "{}", snapshot_response.body);
    let snapshot: EncryptedCatalogSnapshot = data(&snapshot_response);
    assert_eq!(snapshot.cursor, 1);
    assert_eq!(snapshot.pages.len(), 1);
    assert_eq!(snapshot.pages[0].revision, 1);
    assert!(snapshot.shared_pages.is_empty());

    assert_eq!(
        server
            .handle(&v2_auth(
                &owner,
                Method::Put,
                "/api/v2/e2ee/pages/p-home",
                Some(put("Peer title after snapshot", Some(1))),
            ))
            .status,
        200
    );
    let delta_response = server.handle(&v2_auth(
        &owner,
        Method::Get,
        &format!("/api/v2/e2ee/catalog?since={}", snapshot.cursor),
        None,
    ));
    let delta: EncryptedCatalogDelta = data(&delta_response);
    assert_eq!(delta.cursor, 2);
    assert!(!delta.reset_required);
    assert_eq!(delta.changed_pages.len(), 1);
    assert_eq!(delta.changed_pages[0].revision, 2);
}

#[test]
fn encrypted_catalog_delta_tracks_page_changes_removals_and_directory_reset() {
    use ion_of_notes::e2ee::catalog::EncryptedCatalogDelta;

    const WORKSPACE: &str = "ws-sharing";
    const PAGE: &str = "p-home";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let initial = server.handle(&v2_auth(
        &owner,
        Method::Get,
        "/api/v2/e2ee/catalog?since=0",
        None,
    ));
    assert_eq!(initial.status, 200, "{}", initial.body);
    let initial: EncryptedCatalogDelta = data(&initial);
    assert_eq!(initial.cursor, 0);
    assert!(!initial.reset_required);
    assert!(initial.changed_pages.is_empty());

    let page = Workspace::seed("incremental").page(PAGE).unwrap().clone();
    let (_, key) = keypairs(WORKSPACE, PAGE);
    let blob = encrypt_page_content(&page, &key, WORKSPACE).unwrap();
    let put = EncryptedE2eePageInput {
        blob,
        expected_revision: None,
    };
    assert_eq!(
        server
            .handle(&v2_auth(
                &owner,
                Method::Put,
                "/api/v2/e2ee/pages/p-home",
                Some(serde_json::to_string(&put).unwrap()),
            ))
            .status,
        200
    );
    let changed = server.handle(&v2_auth(
        &owner,
        Method::Get,
        "/api/v2/e2ee/catalog?since=0",
        None,
    ));
    let changed: EncryptedCatalogDelta = data(&changed);
    assert_eq!(changed.cursor, 1);
    assert!(!changed.reset_required);
    assert_eq!(changed.changed_pages.len(), 1);
    assert_eq!(changed.changed_pages[0].page_id, PAGE);
    assert_eq!(changed.changed_pages[0].revision, 1);

    let unchanged = server.handle(&v2_auth(
        &owner,
        Method::Get,
        "/api/v2/e2ee/catalog?since=1",
        None,
    ));
    let unchanged: EncryptedCatalogDelta = data(&unchanged);
    assert_eq!(unchanged.cursor, 1);
    assert!(!unchanged.reset_required);
    assert!(unchanged.changed_pages.is_empty());
    assert!(unchanged.removed_pages.is_empty());

    assert_eq!(
        server
            .handle(&v2_auth(
                &owner,
                Method::Delete,
                "/api/v2/e2ee/pages/p-home",
                None,
            ))
            .status,
        200
    );
    let removed = server.handle(&v2_auth(
        &owner,
        Method::Get,
        "/api/v2/e2ee/catalog?since=1",
        None,
    ));
    let removed: EncryptedCatalogDelta = data(&removed);
    assert_eq!(removed.cursor, 2);
    assert!(!removed.reset_required);
    assert_eq!(removed.removed_pages, vec![PAGE.to_string()]);

    let member = server.handle(&v2_auth(
        &owner,
        Method::Post,
        "/api/v2/members",
        Some(
            serde_json::to_string(&ion_of_notes::collab::MemberDraft {
                name: "Directory Change".into(),
                email: "directory@workspace.local".into(),
                role: Role::Member,
            })
            .unwrap(),
        ),
    ));
    assert_eq!(member.status, 201, "{}", member.body);
    let reset = server.handle(&v2_auth(
        &owner,
        Method::Get,
        "/api/v2/e2ee/catalog?since=2",
        None,
    ));
    let reset: EncryptedCatalogDelta = data(&reset);
    assert_eq!(reset.cursor, 3);
    assert!(
        reset.reset_required,
        "directory changes require a full refresh"
    );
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
    assert_eq!(
        reopened.page_lifecycle("page"),
        ion_of_notes::model::MlsGroupLifecycle::Removed
    );
    assert!(reopened.epoch_key("ws-checkpoint", "page").is_err());
    store_mls_device(&store, &reopened).unwrap();
    drop(reopened);

    // Re-admission replaces the removed local group only after the new
    // Welcome is valid and the persisted checkpoint is reopened.
    let mut reopened =
        load_mls_device(&store, serde_json::from_str(&recipient_serialized).unwrap()).unwrap();
    assert_eq!(
        reopened.page_lifecycle("page"),
        ion_of_notes::model::MlsGroupLifecycle::Removed
    );
    let readmit_package = reopened.generate_key_package().unwrap();
    let readmit = owner
        .add_device_to_page("ws-checkpoint", "page", &readmit_package)
        .unwrap();
    reopened
        .join_page_group("ws-checkpoint", "page", &readmit)
        .unwrap();
    assert_eq!(
        reopened.page_lifecycle("page"),
        ion_of_notes::model::MlsGroupLifecycle::Active
    );
    store_mls_device(&store, &reopened).unwrap();
    let reopened =
        load_mls_device(&store, serde_json::from_str(&recipient_serialized).unwrap()).unwrap();
    assert_eq!(
        owner.epoch_key("ws-checkpoint", "page").unwrap(),
        reopened.epoch_key("ws-checkpoint", "page").unwrap()
    );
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

#[test]
fn managed_mls_page_grants_rotates_and_rejects_a_stale_writer() {
    use ion_of_notes::e2ee::sharing::{
        MlsAction, MlsChange, MlsMutationResult, MlsRequest, MlsSharedPage,
    };
    use ion_of_notes::model::{
        DeviceRevocationInput, decrypt_page_content, device_revocation_payload,
    };
    use ion_of_notes::store::SqliteStore;
    use std::collections::BTreeMap;

    const WORKSPACE: &str = "ws-sharing";
    const PAGE: &str = "p-home";
    const PATH: &str = "/api/v2/e2ee/mls/mutations";
    let dir = common::temp_dir("mls-sharing");
    let database = dir.join("workspace.sqlite3");
    let mut server = sharing_server_with_store(SqliteStore::open(&database).unwrap());
    let owner = login(&mut server, "owner@workspace.local");
    let reader = login(&mut server, "editor@workspace.local");
    let mut alice =
        MlsDevice::new(DeviceIdentity::generate(WORKSPACE, "m-owner", "alice", "Desktop").unwrap());
    let mut bob =
        MlsDevice::new(DeviceIdentity::generate(WORKSPACE, "m-editor", "bob", "Laptop").unwrap());
    for (token, device) in [(&owner, &alice), (&reader, &bob)] {
        let enrollment = device.identity().enrollment(None).unwrap();
        let response = server.handle(&v2_auth(
            token,
            Method::Post,
            "/api/v2/e2ee/devices",
            Some(serde_json::to_string(&enrollment).unwrap()),
        ));
        assert_eq!(response.status, 201, "{}", response.body);
    }
    let page = Workspace::seed("source").page(PAGE).unwrap().clone();
    let (_, legacy_key) = keypairs(WORKSPACE, PAGE);
    let legacy = EncryptedE2eePageInput {
        blob: encrypt_page_content(&page, &legacy_key, WORKSPACE).unwrap(),
        expected_revision: Some(0),
    };
    assert_eq!(
        server
            .handle(&v2_auth(
                &owner,
                Method::Put,
                "/api/v2/e2ee/pages/p-home",
                Some(serde_json::to_string(&legacy).unwrap())
            ))
            .status,
        200
    );

    let package = bob.generate_key_package().unwrap();
    let reference = ion_of_notes::model::validate_mls_key_package(
        server
            .collab
            .e2ee_devices
            .iter()
            .find(|device| device.device_id == "bob")
            .unwrap(),
        &package,
    )
    .unwrap();
    let signed = |device: &MlsDevice, action| MlsRequest::sign(device.identity(), action).unwrap();
    let submit = |server: &mut WorkspaceServer, token: &str, request: &MlsRequest| {
        server.handle(&v2_auth(
            token,
            Method::Post,
            PATH,
            Some(serde_json::to_string(request).unwrap()),
        ))
    };
    let publish = signed(
        &bob,
        MlsAction::PublishPackage {
            package: package.clone(),
        },
    );
    assert_eq!(submit(&mut server, &reader, &publish).status, 200);
    alice.create_page_group(WORKSPACE, PAGE).unwrap();
    let welcome = alice.add_device_to_page(WORKSPACE, PAGE, &package).unwrap();
    bob.join_page_group(WORKSPACE, PAGE, &welcome).unwrap();
    let keys_before = alice.epoch_key(WORKSPACE, PAGE).unwrap();
    let mut grants = BTreeMap::from([
        ("m-owner".into(), Access::Full),
        ("m-editor".into(), Access::View),
    ]);
    let grant = signed(
        &alice,
        MlsAction::Advance {
            page_id: PAGE.into(),
            expected_revision: 1,
            expected_epoch: None,
            grants: grants.clone(),
            changes: vec![MlsChange::Add {
                device_id: "bob".into(),
                package_reference: reference,
                commit: welcome.commit.clone(),
                welcome: welcome.welcome.clone(),
            }],
            blob: alice.seal_group_page(&page, 2).unwrap(),
        },
    );
    assert_eq!(submit(&mut server, &reader, &grant).status, 403);
    let MlsAction::Advance { changes, blob, .. } = &grant.action else {
        unreachable!()
    };
    let rejected = signed(
        &alice,
        MlsAction::Advance {
            page_id: PAGE.into(),
            expected_revision: 1,
            expected_epoch: None,
            grants: BTreeMap::from([("m-owner".into(), Access::Full)]),
            changes: changes.clone(),
            blob: blob.clone(),
        },
    );
    assert_eq!(submit(&mut server, &owner, &rejected).status, 409);
    let rejected_checkpoint = SqliteStore::open(&database)
        .unwrap()
        .load_collab()
        .unwrap()
        .unwrap();
    assert!(!rejected_checkpoint.mls_pages.contains_key(PAGE));
    assert!(rejected_checkpoint.mls_packages.contains_key("bob"));
    assert_eq!(rejected_checkpoint.e2ee_pages[PAGE].revision, 1);
    let enrolled = submit(&mut server, &owner, &grant);
    assert_eq!(enrolled.status, 200, "{}", enrolled.body);
    let view: MlsMutationResult = data(&enrolled);
    assert_eq!(view.page.unwrap().group.epoch, 1);
    assert_eq!(
        submit(&mut server, &owner, &grant).status,
        200,
        "replay of accepted transaction"
    );
    assert_eq!(
        submit(&mut server, &reader, &publish).status,
        409,
        "consumed package cannot be republished"
    );

    let edit = signed(
        &bob,
        MlsAction::Save {
            page_id: PAGE.into(),
            expected_revision: 2,
            epoch: 1,
            blob: bob.seal_group_page(&page, 3).unwrap(),
        },
    );
    assert_eq!(
        submit(&mut server, &reader, &edit).status,
        403,
        "viewer cannot write"
    );

    grants.insert("m-editor".into(), Access::Edit);
    let promote = signed(
        &alice,
        MlsAction::Advance {
            page_id: PAGE.into(),
            expected_revision: 2,
            expected_epoch: Some(1),
            grants: grants.clone(),
            changes: vec![],
            blob: alice.seal_group_page(&page, 3).unwrap(),
        },
    );
    assert_eq!(submit(&mut server, &owner, &promote).status, 200);
    assert_eq!(
        submit(&mut server, &reader, &edit).status,
        409,
        "stale revisions are rejected"
    );
    let edit = signed(
        &bob,
        MlsAction::Save {
            page_id: PAGE.into(),
            expected_revision: 3,
            epoch: 1,
            blob: bob.seal_group_page(&page, 4).unwrap(),
        },
    );
    assert_eq!(submit(&mut server, &reader, &edit).status, 200);
    let replay = submit(&mut server, &reader, &edit);
    assert_eq!(
        replay.status, 200,
        "an already applied save must replay its confirmation: {}",
        replay.body
    );
    let replayed: MlsMutationResult = data(&replay);
    assert_eq!(replayed.page.unwrap().page.revision, 4);
    let persisted_after_replay = SqliteStore::open(&database)
        .unwrap()
        .load_collab()
        .unwrap()
        .unwrap();
    assert_eq!(persisted_after_replay.e2ee_pages[PAGE].revision, 4);

    let backup_device =
        DeviceIdentity::generate(WORKSPACE, "m-editor", "bob-backup", "Backup").unwrap();
    let enrollment = backup_device.enrollment(Some(bob.identity())).unwrap();
    let response = server.handle(&v2_auth(
        &reader,
        Method::Post,
        "/api/v2/e2ee/devices",
        Some(serde_json::to_string(&enrollment).unwrap()),
    ));
    assert_eq!(response.status, 201);
    // Start at the verified directory state. Code confirmation is covered by e2ee_identity.
    server
        .collab
        .e2ee_devices
        .iter_mut()
        .find(|device| device.device_id == "bob-backup")
        .unwrap()
        .trusted_at = Some(now_iso());
    let revocation = DeviceRevocationInput {
        signed_by: "bob-backup".into(),
        signature: backup_device
            .sign(&device_revocation_payload(
                WORKSPACE,
                "m-editor",
                "bob",
                "bob-backup",
            ))
            .unwrap(),
    };
    assert_eq!(
        server
            .handle(&v2_auth(
                &reader,
                Method::Delete,
                "/api/v2/e2ee/devices/bob",
                Some(serde_json::to_string(&revocation).unwrap())
            ))
            .status,
        200
    );
    let unsafe_write = signed(
        &alice,
        MlsAction::Save {
            page_id: PAGE.into(),
            expected_revision: 4,
            epoch: 1,
            blob: alice.seal_group_page(&page, 5).unwrap(),
        },
    );
    assert_eq!(
        submit(&mut server, &owner, &unsafe_write).status,
        409,
        "epoch must rotate after revocation"
    );

    let removal = alice
        .remove_member_from_page(WORKSPACE, PAGE, "m-editor", "bob")
        .unwrap();
    grants.remove("m-editor");
    let mut rotated_page = page.clone();
    rotated_page.title = "Only remaining members can read this".into();
    let remove = signed(
        &alice,
        MlsAction::Advance {
            page_id: PAGE.into(),
            expected_revision: 4,
            expected_epoch: Some(1),
            grants,
            changes: vec![MlsChange::Remove {
                device_id: "bob".into(),
                commit: removal,
            }],
            blob: alice.seal_group_page(&rotated_page, 5).unwrap(),
        },
    );
    let committed = submit(&mut server, &owner, &remove);
    assert_eq!(committed.status, 200, "{}", committed.body);
    let shared: MlsMutationResult = data(&committed);
    let shared = shared.page.unwrap();
    assert_eq!(shared.group.epoch, 2);
    assert_eq!(alice.open_group_page(&shared.page).unwrap(), rotated_page);
    assert!(bob.open_group_page(&shared.page).is_err());
    assert!(decrypt_page_content(&shared.page.blob, &keys_before, WORKSPACE, PAGE).is_err());
    assert_eq!(submit(&mut server, &reader, &edit).status, 403);
    let response = server.handle(&v2_auth(
        &reader,
        Method::Get,
        "/api/v2/e2ee/mls/pages",
        None,
    ));
    assert!(data::<Vec<MlsSharedPage>>(&response).is_empty());
    assert_eq!(
        server
            .handle(&v2_auth(
                &owner,
                Method::Put,
                "/api/v2/e2ee/pages/p-home",
                Some(serde_json::to_string(&legacy).unwrap())
            ))
            .status,
        409,
        "legacy ciphertext cannot bypass epoch checks"
    );
    let persisted = SqliteStore::open(&database)
        .unwrap()
        .load_collab()
        .unwrap()
        .unwrap();
    assert_eq!(persisted.mls_pages[PAGE], shared.group);
    assert_eq!(persisted.e2ee_pages[PAGE], shared.page);
    assert!(persisted.mls_packages.is_empty());
    drop(server);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mls_client_recovers_after_restart_and_rotates_shared_content() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::sharing::{MlsAction, MlsRequest, PermissionChange, SharingSession};
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_active_device_identity, load_mls_device,
    };
    use ion_of_notes::server::ApiResponse;

    struct DropFirstAdvance {
        server: WorkspaceServer,
        dropped: bool,
    }

    impl RequestTransport for DropFirstAdvance {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.server.handle(request);
            if response.status == 200
                && !self.dropped
                && request.path == "/api/v2/e2ee/mls/mutations"
                && request
                    .body
                    .as_deref()
                    .and_then(|body| serde_json::from_str::<MlsRequest>(body).ok())
                    .is_some_and(|request| matches!(request.action, MlsAction::Advance { .. }))
            {
                self.dropped = true;
                return ApiResponse {
                    status: 503,
                    body: "acknowledgement lost".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    const WORKSPACE: &str = "ws-sharing";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let recipient = login(&mut server, "editor@workspace.local");
    let owner_store = MemoryCredentialStore::default();
    let recipient_store = MemoryCredentialStore::default();
    let owner_token = owner.clone();
    let mut client = Client::with_token(
        DropFirstAdvance {
            server,
            dropped: false,
        },
        owner.clone(),
    );
    let setup = initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let mut page = Workspace::seed("MLS client")
        .page("p-home")
        .unwrap()
        .clone();
    page.title = "Shared private title".into();
    let key = derive_page_key(&setup.content_key, WORKSPACE, &page.id).unwrap();
    client
        .put_e2ee_page_v2(
            &page.id,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();

    let mut client = Client::with_token(client.into_inner(), recipient.clone());
    let mut reader = SharingSession::new(&mut client, &recipient_store, WORKSPACE, "m-editor");
    reader.enable().unwrap();
    let recipient_device = load_active_device_identity(&recipient_store, WORKSPACE, "m-editor")
        .unwrap()
        .unwrap()
        .device_id;
    assert!(reader.refresh().unwrap().pages.is_empty());

    let mut client = Client::with_token(client.into_inner(), owner.clone());
    let mut manager = SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner");
    let result = manager.set_permission(
        &page,
        1,
        PermissionChange::Set {
            member_id: "m-editor".into(),
            access: Access::Edit,
        },
    );
    assert!(
        result.is_err(),
        "the original commit acknowledgement was lost"
    );
    let mut manager = SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner");
    let recovered = manager.refresh().unwrap();
    let shared = &recovered.pages[0].shared;
    assert_eq!(shared.group.epoch, 1);
    assert_eq!(shared.page.revision, 2);
    assert_eq!(shared.group.transitions.len(), 1);

    let mut client = Client::with_token(client.into_inner(), recipient.clone());
    let mut reader = SharingSession::new(&mut client, &recipient_store, WORKSPACE, "m-editor");
    let received = reader.refresh().unwrap();
    assert_eq!(received.pages[0].page, page);
    let mut edited = received.pages[0].page.clone();
    edited.title = "Edited by the recipient".into();
    let saved = reader.save(&edited, 2, 1).unwrap();
    assert_eq!(saved.page.revision, 3);

    let mut client = Client::with_token(client.into_inner(), owner.clone());
    let login_again = owner;
    let mut manager = SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner");
    assert_eq!(manager.refresh().unwrap().pages[0].page, edited);
    let identity = load_active_device_identity(&recipient_store, WORKSPACE, "m-editor")
        .unwrap()
        .unwrap();
    let previous_device = load_mls_device(&recipient_store, identity).unwrap();
    let rotated = manager
        .set_permission(&edited, 3, PermissionChange::Reconcile)
        .unwrap();
    assert_eq!(
        rotated.group.epoch, 2,
        "explicit rekey advances the MLS epoch without a roster change"
    );
    assert_eq!(rotated.group.grants, shared.group.grants);
    assert_eq!(rotated.page.revision, 4);
    assert!(previous_device.open_group_page(&rotated.page).is_err());

    let mut client = Client::with_token(client.into_inner(), recipient.clone());
    let mut reader = SharingSession::new(&mut client, &recipient_store, WORKSPACE, "m-editor");
    assert_eq!(reader.refresh().unwrap().pages[0].page, edited);
    let mut client = Client::with_token(client.into_inner(), login_again);
    let mut manager = SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner");
    let revoked = manager
        .set_permission(
            &edited,
            4,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::None,
            },
        )
        .unwrap();
    assert_eq!(revoked.group.epoch, 3);
    assert_eq!(revoked.page.revision, 5);

    let mut client = Client::with_token(client.into_inner(), recipient.clone());
    let mut reader = SharingSession::new(&mut client, &recipient_store, WORKSPACE, "m-editor");
    assert!(reader.refresh().unwrap().pages.is_empty());
    assert!(reader.save(&edited, 3, 1).is_err());

    // Readmission: the removed device publishes a fresh KeyPackage, the owner
    // grants access again and the same device joins the page group again.
    let mut client = Client::with_token(client.into_inner(), owner_token);
    let mut manager = SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner");
    let readmitted = manager
        .set_permission(
            &edited,
            5,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .expect("readmitting a removed recipient");
    assert_eq!(readmitted.group.epoch, 4);
    assert_eq!(readmitted.page.revision, 6);
    assert!(readmitted.group.devices.contains(&recipient_device));

    let mut client = Client::with_token(client.into_inner(), recipient);
    let mut reader = SharingSession::new(&mut client, &recipient_store, WORKSPACE, "m-editor");
    let reopened = reader.refresh().expect("removed device rejoins");
    assert_eq!(reopened.pages.len(), 1);
    assert_eq!(reopened.pages[0].page.title, "Edited by the recipient");
    assert_eq!(reopened.pages[0].shared.group.epoch, 4);
    let mut after_readmit = reopened.pages[0].page.clone();
    after_readmit.title = "Edited after readmission".into();
    let saved = reader.save(&after_readmit, 6, 4).unwrap();
    assert_eq!(saved.page.revision, 7);
}

#[test]
fn mls_save_reconciles_lost_confirmation_with_the_same_request() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::sharing::{MlsAction, MlsRequest, PermissionChange, SharingSession};
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_active_device_identity, load_mls_device,
    };
    use ion_of_notes::server::ApiResponse;

    struct DropFirstSave {
        server: WorkspaceServer,
        dropped: bool,
    }

    impl RequestTransport for DropFirstSave {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.server.handle(request);
            if response.status == 200
                && !self.dropped
                && request.path == "/api/v2/e2ee/mls/mutations"
                && request
                    .body
                    .as_deref()
                    .and_then(|body| serde_json::from_str::<MlsRequest>(body).ok())
                    .is_some_and(|request| matches!(request.action, MlsAction::Save { .. }))
            {
                self.dropped = true;
                return ApiResponse {
                    status: 503,
                    body: "save acknowledgement lost".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    const WORKSPACE: &str = "ws-sharing";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let editor = login(&mut server, "editor@workspace.local");
    let owner_store = MemoryCredentialStore::default();
    let editor_store = MemoryCredentialStore::default();
    let mut client = Client::with_token(server, owner.clone());
    let setup = initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let page = Workspace::seed("Save replay")
        .page("p-home")
        .unwrap()
        .clone();
    let key = derive_page_key(&setup.content_key, WORKSPACE, &page.id).unwrap();
    client
        .put_e2ee_page_v2(
            &page.id,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), editor.clone());
    SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), owner.clone());
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(
            &page,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();

    let wrapped = DropFirstSave {
        server: client.into_inner(),
        dropped: false,
    };
    let mut client = Client::with_token(wrapped, editor.clone());
    let mut reader = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor");
    let received = reader.refresh().unwrap();
    let mut edited = received.pages[0].page.clone();
    edited.title = "Saved despite lost acknowledgement".into();
    assert!(reader.save(&edited, 2, 1).is_err());
    let recovered = reader
        .save(&edited, 2, 1)
        .expect("retry replays the same signed request");
    assert_eq!(recovered.page.revision, 3);
    assert_eq!(recovered.group.save_receipts.len(), 1);
    assert_eq!(recovered.group.save_receipts[0].expected_revision, 2);

    let identity = load_active_device_identity(&editor_store, WORKSPACE, "m-editor")
        .unwrap()
        .unwrap();
    let device = load_mls_device(&editor_store, identity).unwrap();
    assert_eq!(
        device.open_group_page(&recovered.page).unwrap().title,
        "Saved despite lost acknowledgement"
    );
    let mut client = Client::with_token(client.into_inner(), owner);
    let pages = client.list_mls_pages_v2().unwrap();
    assert_eq!(pages[0].page.revision, 3);
}

#[test]
fn mls_save_reconciles_lost_confirmation_then_preserves_newer_draft() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::sharing::{MlsAction, MlsRequest, PermissionChange, SharingSession};
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_active_device_identity, load_mls_device,
    };
    use ion_of_notes::server::ApiResponse;

    struct DropFirstSave {
        server: WorkspaceServer,
        dropped: bool,
    }

    impl RequestTransport for DropFirstSave {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.server.handle(request);
            if response.status == 200
                && !self.dropped
                && request.path == "/api/v2/e2ee/mls/mutations"
                && request
                    .body
                    .as_deref()
                    .and_then(|body| serde_json::from_str::<MlsRequest>(body).ok())
                    .is_some_and(|request| matches!(request.action, MlsAction::Save { .. }))
            {
                self.dropped = true;
                return ApiResponse {
                    status: 503,
                    body: "save acknowledgement lost".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    const WORKSPACE: &str = "ws-sharing";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let editor = login(&mut server, "editor@workspace.local");
    let owner_store = MemoryCredentialStore::default();
    let editor_store = MemoryCredentialStore::default();
    let mut client = Client::with_token(server, owner.clone());
    let setup = initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let page = Workspace::seed("Save replay")
        .page("p-home")
        .unwrap()
        .clone();
    let key = derive_page_key(&setup.content_key, WORKSPACE, &page.id).unwrap();
    client
        .put_e2ee_page_v2(
            &page.id,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), editor.clone());
    SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), owner.clone());
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(
            &page,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();

    let wrapped = DropFirstSave {
        server: client.into_inner(),
        dropped: false,
    };
    let mut client = Client::with_token(wrapped, editor.clone());
    let mut reader = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor");
    let received = reader.refresh().unwrap();
    let mut first = received.pages[0].page.clone();
    first.title = "Saved despite lost acknowledgement".into();
    assert!(reader.save(&first, 2, 1).is_err());

    let mut newer = first.clone();
    newer.title = "newer draft".into();
    let saved = reader
        .save(&newer, 2, 1)
        .expect("reconciling the lost save must then persist the newer draft");
    assert_eq!(saved.page.revision, 4);
    let identity = load_active_device_identity(&editor_store, WORKSPACE, "m-editor")
        .unwrap()
        .unwrap();
    let device = load_mls_device(&editor_store, identity).unwrap();
    assert_eq!(
        device.open_group_page(&saved.page).unwrap().title,
        "newer draft"
    );
    let mut client = Client::with_token(client.into_inner(), owner);
    let pages = client.list_mls_pages_v2().unwrap();
    assert_eq!(pages[0].page.revision, 4);
    assert_eq!(
        device.open_group_page(&pages[0].page).unwrap().title,
        "newer draft"
    );
}

#[test]
fn mls_recovery_rejects_saving_over_a_peer_confirmed_revision() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::initialize_e2ee_workspace;
    use ion_of_notes::e2ee::sharing::{MlsAction, MlsRequest, PermissionChange, SharingSession};
    use ion_of_notes::server::ApiResponse;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct SharedServer(Arc<Mutex<WorkspaceServer>>);
    impl RequestTransport for SharedServer {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            self.0.lock().expect("server lock").handle(request)
        }
    }
    struct DropFirstSave {
        inner: SharedServer,
        dropped: bool,
    }
    impl RequestTransport for DropFirstSave {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.inner.handle(request);
            if response.status == 200
                && !self.dropped
                && request.path == "/api/v2/e2ee/mls/mutations"
                && request
                    .body
                    .as_deref()
                    .and_then(|body| serde_json::from_str::<MlsRequest>(body).ok())
                    .is_some_and(|request| matches!(request.action, MlsAction::Save { .. }))
            {
                self.dropped = true;
                return ApiResponse {
                    status: 503,
                    body: "save acknowledgement lost".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    const WORKSPACE: &str = "ws-sharing";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let editor = login(&mut server, "editor@workspace.local");
    let shared = SharedServer(Arc::new(Mutex::new(server)));
    let owner_store = MemoryCredentialStore::default();
    let editor_store = MemoryCredentialStore::default();
    let mut owner_client = Client::with_token(shared.clone(), owner.clone());
    let setup =
        initialize_e2ee_workspace(&mut owner_client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let page = Workspace::seed("Peer overwrite")
        .page("p-home")
        .unwrap()
        .clone();
    let key = derive_page_key(&setup.content_key, WORKSPACE, &page.id).unwrap();
    owner_client
        .put_e2ee_page_v2(
            &page.id,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    SharingSession::new(&mut owner_client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut editor_client = Client::with_token(shared.clone(), editor.clone());
    SharingSession::new(&mut editor_client, &editor_store, WORKSPACE, "m-editor")
        .enable()
        .unwrap();
    let mut owner_client = Client::with_token(shared.clone(), owner.clone());
    SharingSession::new(&mut owner_client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(
            &page,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();

    let wrapped = DropFirstSave {
        inner: shared.clone(),
        dropped: false,
    };
    let mut editor_client = Client::with_token(wrapped, editor.clone());
    let mut editor_session =
        SharingSession::new(&mut editor_client, &editor_store, WORKSPACE, "m-editor");
    let received = editor_session.refresh().unwrap();
    let mut first = received.pages[0].page.clone();
    first.title = "lost acknowledgement draft".into();
    assert!(editor_session.save(&first, 2, 1).is_err());

    let mut owner_client = Client::with_token(shared.clone(), owner.clone());
    let mut owner_session =
        SharingSession::new(&mut owner_client, &owner_store, WORKSPACE, "m-owner");
    let owner_catalog = owner_session.refresh().unwrap();
    assert_eq!(owner_catalog.pages[0].shared.page.revision, 3);
    let mut peer = owner_catalog.pages[0].page.clone();
    peer.title = "peer confirmed".into();
    let peer_saved = owner_session
        .save(&peer, 3, owner_catalog.pages[0].shared.group.epoch)
        .expect("peer save after the editor's lost acknowledgement");
    assert_eq!(peer_saved.page.revision, 4);

    let mut draft = first.clone();
    draft.title = "newer local draft".into();
    let error = editor_session
        .save(&draft, 2, 1)
        .expect_err("a draft based on revision 2 must not overwrite peer revision 4");
    assert!(
        error.to_string().contains("changed"),
        "conflict error should explain the concurrent revision: {error}"
    );
    let mut owner_client = Client::with_token(shared.clone(), owner.clone());
    let pages = owner_client.list_mls_pages_v2().unwrap();
    assert_eq!(pages[0].page.revision, 4);
    let identity =
        ion_of_notes::e2ee::load_active_device_identity(&owner_store, WORKSPACE, "m-owner")
            .unwrap()
            .unwrap();
    let owner_device = ion_of_notes::e2ee::load_mls_device(&owner_store, identity).unwrap();
    assert_eq!(
        owner_device.open_group_page(&pages[0].page).unwrap().title,
        "peer confirmed"
    );
}

#[test]
fn mls_refresh_returns_the_recovered_revision_after_pending_save() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::initialize_e2ee_workspace;
    use ion_of_notes::e2ee::sharing::{MlsAction, MlsRequest, PermissionChange, SharingSession};
    use ion_of_notes::server::ApiResponse;

    struct DropFirstSave {
        server: WorkspaceServer,
        dropped: bool,
    }
    impl RequestTransport for DropFirstSave {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let is_save = request.path == "/api/v2/e2ee/mls/mutations"
                && request
                    .body
                    .as_deref()
                    .and_then(|body| serde_json::from_str::<MlsRequest>(body).ok())
                    .is_some_and(|request| matches!(request.action, MlsAction::Save { .. }));
            if is_save && !self.dropped {
                self.dropped = true;
                return ApiResponse {
                    status: 503,
                    body: "save failed before reaching server".into(),
                    request_id: None,
                };
            }
            self.server.handle(request)
        }
    }

    const WORKSPACE: &str = "ws-sharing";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let editor = login(&mut server, "editor@workspace.local");
    let owner_store = MemoryCredentialStore::default();
    let editor_store = MemoryCredentialStore::default();
    let mut client = Client::with_token(server, owner.clone());
    let setup = initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let page = Workspace::seed("Refresh recovery")
        .page("p-home")
        .unwrap()
        .clone();
    let key = derive_page_key(&setup.content_key, WORKSPACE, &page.id).unwrap();
    client
        .put_e2ee_page_v2(
            &page.id,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), editor.clone());
    SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), owner.clone());
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(
            &page,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();

    let wrapped = DropFirstSave {
        server: client.into_inner(),
        dropped: false,
    };
    let mut client = Client::with_token(wrapped, editor.clone());
    let mut reader = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor");
    let received = reader.refresh().unwrap();
    assert_eq!(received.pages[0].shared.page.revision, 2);
    let mut edited = received.pages[0].page.clone();
    edited.title = "Recovered before catalog".into();
    assert!(reader.save(&edited, 2, 1).is_err());

    let refreshed = reader
        .refresh()
        .expect("refresh must reconcile the pending save before returning the catalog");
    assert_eq!(refreshed.pages.len(), 1);
    assert_eq!(
        refreshed.pages[0].shared.page.revision, 3,
        "catalog must reflect the revision recovered during this refresh"
    );
    assert_eq!(refreshed.pages[0].page.title, "Recovered before catalog");
}

#[test]
fn mls_refresh_reconciles_pending_save_after_credentials_reopen() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::FileCredentialStore;
    use ion_of_notes::e2ee::sharing::{MlsAction, MlsRequest, PermissionChange, SharingSession};
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_active_device_identity, load_mls_device,
    };
    use ion_of_notes::server::ApiResponse;
    use ion_of_notes::store::SqliteStore;

    struct DropFirstSave {
        server: WorkspaceServer,
        dropped: bool,
    }

    impl RequestTransport for DropFirstSave {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.server.handle(request);
            if response.status == 200
                && !self.dropped
                && request.path == "/api/v2/e2ee/mls/mutations"
                && request
                    .body
                    .as_deref()
                    .and_then(|body| serde_json::from_str::<MlsRequest>(body).ok())
                    .is_some_and(|request| matches!(request.action, MlsAction::Save { .. }))
            {
                self.dropped = true;
                return ApiResponse {
                    status: 503,
                    body: "save acknowledgement lost".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    const WORKSPACE: &str = "ws-sharing";
    let dir = common::temp_dir("mls-save-reopen");
    let database = dir.join("workspace.sqlite3");
    let credentials = dir.join("credentials.json");
    let mut server = sharing_server_with_store(SqliteStore::open(&database).unwrap());
    let owner = login(&mut server, "owner@workspace.local");
    let editor = login(&mut server, "editor@workspace.local");
    let owner_store = FileCredentialStore::new(dir.join("owner-credentials.json"));
    let editor_store = FileCredentialStore::new(credentials.clone());
    let mut client = Client::with_token(server, owner.clone());
    let setup = initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let page = Workspace::seed("Save reopen")
        .page("p-home")
        .unwrap()
        .clone();
    let key = derive_page_key(&setup.content_key, WORKSPACE, &page.id).unwrap();
    client
        .put_e2ee_page_v2(
            &page.id,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), editor.clone());
    SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), owner.clone());
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(
            &page,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();

    let wrapped = DropFirstSave {
        server: client.into_inner(),
        dropped: false,
    };
    let mut client = Client::with_token(wrapped, editor.clone());
    let mut first_session = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor");
    let received = first_session.refresh().unwrap();
    let mut edited = received.pages[0].page.clone();
    edited.title = "Saved despite lost acknowledgement".into();
    assert!(first_session.save(&edited, 2, 1).is_err());

    let mut client = Client::with_token(client.into_inner(), editor);
    let reopened_store = FileCredentialStore::new(credentials);
    let mut reader = SharingSession::new(&mut client, &reopened_store, WORKSPACE, "m-editor");
    let reopened = reader
        .refresh()
        .expect("reopen reconciles the pending save");
    assert_eq!(reopened.pages.len(), 1);
    assert_eq!(reopened.pages[0].shared.page.revision, 3);
    assert_eq!(
        reopened.pages[0].page.title,
        "Saved despite lost acknowledgement"
    );
    let mut next = reopened.pages[0].page.clone();
    next.title = "after reopen".into();
    let saved = reader
        .save(
            &next,
            reopened.pages[0].shared.page.revision,
            reopened.pages[0].shared.group.epoch,
        )
        .expect("a reconciled page must accept the next save");
    assert_eq!(saved.page.revision, 4);
    let identity = load_active_device_identity(&reopened_store, WORKSPACE, "m-editor")
        .unwrap()
        .unwrap();
    let device = load_mls_device(&reopened_store, identity).unwrap();
    assert_eq!(
        device.open_group_page(&saved.page).unwrap().title,
        "after reopen"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn mls_combined_recovery_conflict_and_restart_rehearsal() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::initialize_e2ee_workspace;
    use ion_of_notes::e2ee::sharing::{MlsAction, MlsRequest, PermissionChange, SharingSession};
    use ion_of_notes::server::ApiResponse;
    use ion_of_notes::store::SqliteStore;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct SharedServer(Arc<Mutex<WorkspaceServer>>);
    impl RequestTransport for SharedServer {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            self.0.lock().expect("server lock").handle(request)
        }
    }
    struct DropFirstSave {
        inner: SharedServer,
        dropped: bool,
    }
    impl RequestTransport for DropFirstSave {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let response = self.inner.handle(request);
            if response.status == 200
                && !self.dropped
                && request.path == "/api/v2/e2ee/mls/mutations"
                && request
                    .body
                    .as_deref()
                    .and_then(|body| serde_json::from_str::<MlsRequest>(body).ok())
                    .is_some_and(|request| matches!(request.action, MlsAction::Save { .. }))
            {
                self.dropped = true;
                return ApiResponse {
                    status: 503,
                    body: "save acknowledgement lost".into(),
                    request_id: None,
                };
            }
            response
        }
    }

    const WORKSPACE: &str = "ws-sharing";
    let dir = common::temp_dir("mls-combined-recovery");
    let database = dir.join("workspace.sqlite3");
    let store = SqliteStore::open(&database).expect("sqlite");
    let mut server = sharing_server_with_store(store.clone());
    let owner = login(&mut server, "owner@workspace.local");
    let editor = login(&mut server, "editor@workspace.local");
    let shared = SharedServer(Arc::new(Mutex::new(server)));
    let owner_store = MemoryCredentialStore::default();
    let editor_store = MemoryCredentialStore::default();
    let mut owner_client = Client::with_token(shared.clone(), owner.clone());
    let setup =
        initialize_e2ee_workspace(&mut owner_client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let page = Workspace::seed("Combined recovery")
        .page("p-home")
        .unwrap()
        .clone();
    let key = derive_page_key(&setup.content_key, WORKSPACE, &page.id).unwrap();
    owner_client
        .put_e2ee_page_v2(
            &page.id,
            &EncryptedE2eePageInput {
                blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                expected_revision: Some(0),
            },
        )
        .unwrap();
    SharingSession::new(&mut owner_client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut editor_client = Client::with_token(shared.clone(), editor.clone());
    SharingSession::new(&mut editor_client, &editor_store, WORKSPACE, "m-editor")
        .enable()
        .unwrap();
    let mut owner_client = Client::with_token(shared.clone(), owner.clone());
    SharingSession::new(&mut owner_client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(
            &page,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();

    let wrapped = DropFirstSave {
        inner: shared.clone(),
        dropped: false,
    };
    let mut editor_client = Client::with_token(wrapped, editor.clone());
    let mut editor_session =
        SharingSession::new(&mut editor_client, &editor_store, WORKSPACE, "m-editor");
    let received = editor_session.refresh().unwrap();
    let mut first = received.pages[0].page.clone();
    first.title = "lost acknowledgement".into();
    assert!(editor_session.save(&first, 2, 1).is_err());

    let mut owner_client = Client::with_token(shared.clone(), owner.clone());
    let mut owner_session =
        SharingSession::new(&mut owner_client, &owner_store, WORKSPACE, "m-owner");
    let owner_catalog = owner_session.refresh().unwrap();
    let mut peer = owner_catalog.pages[0].page.clone();
    peer.title = "peer confirmed".into();
    owner_session
        .save(&peer, 3, owner_catalog.pages[0].shared.group.epoch)
        .unwrap();

    let mut draft = first.clone();
    draft.title = "conflicting draft".into();
    assert!(
        editor_session.save(&draft, 2, 1).is_err(),
        "conflicting draft must not overwrite peer revision 4"
    );
    let refreshed = editor_session.refresh().unwrap();
    assert_eq!(refreshed.pages[0].shared.page.revision, 4);
    assert_eq!(refreshed.pages[0].page.title, "peer confirmed");
    let mut merged = refreshed.pages[0].page.clone();
    merged.title = "recovered after conflict".into();
    let saved = editor_session
        .save(&merged, 4, refreshed.pages[0].shared.group.epoch)
        .expect("a draft based on the refreshed revision must save");
    assert_eq!(saved.page.revision, 5);

    drop(editor_client);
    drop(owner_client);
    let persisted_store = SqliteStore::open(&database).expect("reopen sqlite");
    let collab = persisted_store
        .load_collab()
        .expect("load collab")
        .expect("collab");
    let page = collab.e2ee_pages.get("p-home").expect("persisted page");
    assert_eq!(page.revision, 5);
    let identity =
        ion_of_notes::e2ee::load_active_device_identity(&owner_store, WORKSPACE, "m-owner")
            .unwrap()
            .unwrap();
    let owner_device = ion_of_notes::e2ee::load_mls_device(&owner_store, identity).unwrap();
    assert_eq!(
        owner_device.open_group_page(page).unwrap().title,
        "recovered after conflict"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn mls_refresh_isolates_invalid_pages_and_persists_valid_progress() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::sharing::{EncryptedPageState, PermissionChange, SharingSession};
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_active_device_identity, load_mls_device,
    };

    const WORKSPACE: &str = "ws-sharing";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let editor = login(&mut server, "editor@workspace.local");
    let owner_store = MemoryCredentialStore::default();
    let editor_store = MemoryCredentialStore::default();
    let mut client = Client::with_token(server, owner.clone());
    let setup = initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", &owner_store).unwrap();
    let page_a = Workspace::seed("source").page("p-home").unwrap().clone();
    let mut page_0 = ion_of_notes::model::Page::new("page-0", "Valid page 0", "");
    page_0.blocks.push(ion_of_notes::model::Block::new(
        "block-0",
        ion_of_notes::model::BlockKind::Paragraph,
        "Processed before the invalid page.",
    ));
    let mut page_b = ion_of_notes::model::Page::new("page-b", "Valid page B", "");
    page_b.blocks.push(ion_of_notes::model::Block::new(
        "block-b",
        ion_of_notes::model::BlockKind::Paragraph,
        "Still available while another page recovers.",
    ));
    for page in [&page_a, &page_0, &page_b] {
        let key = derive_page_key(&setup.content_key, WORKSPACE, &page.id).unwrap();
        client
            .put_e2ee_page_v2(
                &page.id,
                &EncryptedE2eePageInput {
                    blob: encrypt_page_content(page, &key, WORKSPACE).unwrap(),
                    expected_revision: Some(0),
                },
            )
            .unwrap();
    }
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), editor.clone());
    SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), owner.clone());
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(
            &page_a,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), editor.clone());
    assert_eq!(
        SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
            .refresh()
            .unwrap()
            .pages
            .len(),
        1
    );
    let mut client = Client::with_token(client.into_inner(), owner.clone());
    let mut manager = SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner");
    manager
        .set_permission(
            &page_0,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), editor.clone());
    let two_pages = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .refresh()
        .unwrap();
    assert_eq!(two_pages.pages.len(), 2);
    let mut client = Client::with_token(client.into_inner(), owner.clone());
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(
            &page_b,
            1,
            PermissionChange::Set {
                member_id: "m-editor".into(),
                access: Access::Edit,
            },
        )
        .unwrap();

    let mut client = Client::with_token(client.into_inner(), editor.clone());
    let initial = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .refresh()
        .unwrap();
    assert_eq!(initial.pages.len(), 3);
    assert!(initial.issues.is_empty());

    let mut client = Client::with_token(client.into_inner(), owner.clone());
    let rotated_b = SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .set_permission(&page_b, 2, PermissionChange::Reconcile)
        .unwrap();
    assert_eq!(rotated_b.group.epoch, 2);

    let mut server = client.into_inner();
    server.collab.mls_pages.get_mut(&page_a.id).unwrap().epoch = 99;
    let mut client = Client::with_token(server, editor.clone());
    let isolated = SharingSession::new(&mut client, &editor_store, WORKSPACE, "m-editor")
        .refresh()
        .expect("one invalid page must not fail the catalog");
    assert_eq!(isolated.pages.len(), 2);
    let titles: Vec<&str> = isolated
        .pages
        .iter()
        .map(|page| page.page.title.as_str())
        .collect();
    assert!(titles.contains(&"Valid page 0"));
    assert!(titles.contains(&"Valid page B"));
    assert_eq!(
        isolated
            .pages
            .iter()
            .find(|page| page.page.id == page_b.id)
            .unwrap()
            .shared
            .group
            .epoch,
        2
    );
    assert_eq!(isolated.issues.len(), 1);
    assert_eq!(isolated.issues[0].page_id, page_a.id);
    assert_eq!(
        isolated.issues[0].state,
        EncryptedPageState::RecoveryRequired
    );

    let identity = load_active_device_identity(&editor_store, WORKSPACE, "m-editor")
        .unwrap()
        .unwrap();
    let persisted = load_mls_device(&editor_store, identity).unwrap();
    assert_eq!(persisted.page_epoch(&page_b.id).unwrap(), 2);
    assert_eq!(persisted.page_epoch(&page_a.id).unwrap(), 1);
}

#[test]
fn device_revocation_impact_reports_losing_administrators_without_blocking_revocation() {
    use ion_of_notes::e2ee::sharing::MlsGroupState;
    use ion_of_notes::model::{
        DeviceIdentity, DeviceRecord, DeviceRevocationImpact, DeviceRevocationInput,
        device_revocation_payload, now_iso,
    };
    use std::collections::{BTreeMap, BTreeSet};

    const WORKSPACE: &str = "ws-sharing";
    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let record = |identity: &DeviceIdentity, member: &str, label: &str| {
        let input = identity.enrollment(None).unwrap();
        DeviceRecord {
            workspace_id: WORKSPACE.into(),
            member_id: member.into(),
            device_id: input.device_id,
            label: label.into(),
            signing_key: input.signing_key,
            hpke_key: input.hpke_key,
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
        }
    };
    let owner_group =
        DeviceIdentity::generate(WORKSPACE, "m-owner", "owner-group", "Group").unwrap();
    let owner_admin =
        DeviceIdentity::generate(WORKSPACE, "m-owner", "owner-admin", "Admin").unwrap();
    let editor_device =
        DeviceIdentity::generate(WORKSPACE, "m-editor", "editor-group", "Editor").unwrap();
    server
        .collab
        .e2ee_devices
        .push(record(&owner_group, "m-owner", "Owner group"));
    server
        .collab
        .e2ee_devices
        .push(record(&owner_admin, "m-owner", "Owner admin"));
    server
        .collab
        .e2ee_devices
        .push(record(&editor_device, "m-editor", "Editor group"));
    let group = |devices: &[&str], grants: &[(&str, Access)]| MlsGroupState {
        epoch: 1,
        grants: grants
            .iter()
            .map(|(member, access)| ((*member).into(), *access))
            .collect::<BTreeMap<_, _>>(),
        devices: devices
            .iter()
            .map(|device| (*device).into())
            .collect::<BTreeSet<_>>(),
        transitions: Vec::new(),
        save_receipts: Vec::new(),
        history_floor: 0,
    };
    server.collab.mls_pages.insert(
        "p-losing".into(),
        group(
            &["owner-group", "editor-group"],
            &[("m-owner", Access::Full), ("m-editor", Access::View)],
        ),
    );
    server.collab.mls_pages.insert(
        "p-auto".into(),
        group(
            &["owner-group", "editor-group"],
            &[("m-owner", Access::Full), ("m-editor", Access::Full)],
        ),
    );
    server.collab.mls_pages.insert(
        "p-single".into(),
        group(&["owner-group"], &[("m-owner", Access::Full)]),
    );
    let response = server.handle(&v2_auth(
        &owner,
        Method::Get,
        "/api/v2/e2ee/devices/owner-group/revocation-impact",
        None,
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    let impact: DeviceRevocationImpact = data(&response);
    assert_eq!(impact.device_id, "owner-group");
    assert_eq!(impact.affected_pages, 3);
    assert_eq!(impact.auto_updatable_pages, 1);
    assert_eq!(
        impact.pages_losing_last_administrator,
        vec!["p-losing".to_string(), "p-single".to_string()]
    );
    // Emergency revocation is never silently blocked by the diagnostic.
    let revocation = DeviceRevocationInput {
        signed_by: "owner-admin".into(),
        signature: owner_admin
            .sign(&device_revocation_payload(
                WORKSPACE,
                "m-owner",
                "owner-group",
                "owner-admin",
            ))
            .unwrap(),
    };
    let response = server.handle(&v2_auth(
        &owner,
        Method::Delete,
        "/api/v2/e2ee/devices/owner-group",
        Some(serde_json::to_string(&revocation).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    assert!(
        server
            .collab
            .e2ee_devices
            .iter()
            .find(|device| device.device_id == "owner-group")
            .unwrap()
            .revoked_at
            .is_some()
    );
}

#[test]
fn mls_only_reader_pairs_another_trusted_device_without_the_workspace_key() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::sharing::SharingSession;
    use ion_of_notes::e2ee::{
        ack_e2ee_verification, approve_pairing, confirm_e2ee_verification, pairing_request,
        start_device_verification,
    };

    let mut server = sharing_server();
    let token = login(&mut server, "editor@workspace.local");
    let mut client = Client::with_token(server, token);
    let first = MemoryCredentialStore::default();
    let second = MemoryCredentialStore::default();
    SharingSession::new(&mut client, &first, "ws-sharing", "m-editor")
        .enable()
        .unwrap();
    let request = pairing_request(&second, "ws-sharing", "m-editor").unwrap();
    let approved =
        approve_pairing(&mut client, &first, "ws-sharing", "m-editor", &request).unwrap();
    let (challenge, _) = start_device_verification(
        &mut client,
        "ws-sharing",
        "m-editor",
        &approved.device_id,
        &first,
    )
    .unwrap();
    ack_e2ee_verification(
        &mut client,
        "ws-sharing",
        "m-editor",
        &challenge.challenge_id,
        &second,
    )
    .unwrap();
    confirm_e2ee_verification(
        &mut client,
        "ws-sharing",
        "m-editor",
        &challenge.challenge_id,
        &first,
    )
    .unwrap();
    let device = SharingSession::new(&mut client, &second, "ws-sharing", "m-editor")
        .enable()
        .unwrap();
    assert!(device.is_trusted());
    assert!(device.key_envelope.is_none());
    assert!(
        client
            .list_mls_packages_v2()
            .unwrap()
            .iter()
            .any(|package| package.device_id == device.device_id)
    );
}

#[test]
fn mls_recipients_cannot_access_the_owners_legacy_recovery_record() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::initialize_e2ee_workspace;

    let mut server = sharing_server();
    let owner = login(&mut server, "owner@workspace.local");
    let reader = login(&mut server, "editor@workspace.local");
    let mut client = Client::with_token(server, owner.clone());
    initialize_e2ee_workspace(
        &mut client,
        "ws-sharing",
        "m-owner",
        &MemoryCredentialStore::default(),
    )
    .unwrap();
    let original = client.get_e2ee_recovery_v2().unwrap();
    let mut server = client.into_inner();
    let replacement = ion_of_notes::model::EncryptedRecoveryInput {
        envelope: original.envelope.clone(),
    };
    for (method, body) in [
        (Method::Get, None),
        (
            Method::Put,
            Some(serde_json::to_string(&replacement).unwrap()),
        ),
        (Method::Delete, None),
    ] {
        let response = server.handle(&v2_auth(&reader, method, "/api/v2/e2ee/recovery", body));
        assert_eq!(response.status, 403, "{}", response.body);
    }
    assert_eq!(
        Client::with_token(server, owner)
            .get_e2ee_recovery_v2()
            .unwrap(),
        original
    );
}

/// Measures the public catalog flow using a reproducible pruned-history view.
#[test]
fn mls_session_refresh_benchmark() {
    use ion_of_notes::client::Client;
    use ion_of_notes::credential_store::MemoryCredentialStore;
    use ion_of_notes::e2ee::sharing::{
        EncryptedPageState, MlsSharedPage, PermissionChange, SharingSession,
    };
    use ion_of_notes::e2ee::{
        initialize_e2ee_workspace, load_active_device_identity, load_mls_device,
        store_active_device_id, store_device_identity, store_mls_device,
    };
    use ion_of_notes::model::Page;
    use ion_of_notes::server::ApiResponse;
    use std::time::{Duration, Instant};

    if std::env::var_os("ION_OF_NOTES_PERF_MLS_SESSION").as_deref()
        != Some(std::ffi::OsStr::new("1"))
    {
        return;
    }

    fn page_index(page_id: &str) -> usize {
        page_id.strip_prefix("perf-page-").unwrap().parse().unwrap()
    }

    struct CatalogTransport {
        server: WorkspaceServer,
        fail_every: Option<usize>,
    }

    impl RequestTransport for CatalogTransport {
        fn handle(&mut self, request: &ApiRequest) -> ApiResponse {
            let mut response = self.server.handle(request);
            if request.path == "/api/v2/e2ee/mls/pages" && response.status == 200 {
                // Decode and encode the fixture view in every scenario so
                // only the selected delivery histories differ.
                let mut list: Envelope<Vec<MlsSharedPage>> =
                    serde_json::from_str(&response.body).unwrap();
                if let Some(step) = self.fail_every {
                    for shared in list.data.as_mut().unwrap() {
                        if (page_index(&shared.page.page_id) + 1).is_multiple_of(step) {
                            shared.group.transitions.clear();
                            shared.group.history_floor = shared.group.epoch.max(1);
                        }
                    }
                }
                response.body = serde_json::to_string(&list).unwrap();
            }
            response
        }
    }

    fn report(label: &str, groups: usize, mut samples: Vec<Duration>) {
        samples.sort_unstable();
        let percentile =
            |rank: usize| samples[(samples.len() * rank).div_ceil(100) - 1].as_secs_f64() * 1000.0;
        println!(
            "MLS session refresh ({label}): groups={groups} samples={} p50_ms={:.2} p95_ms={:.2}",
            samples.len(),
            percentile(50),
            percentile(95),
        );
    }

    const WORKSPACE: &str = "ws-sharing";
    const RECIPIENT: &str = "m-editor";
    const SAMPLES: usize = 20;
    let groups = std::env::var("ION_OF_NOTES_PERF_MLS_SESSION_GROUPS")
        .map(|input| input.parse::<usize>().expect("numeric group count"))
        .unwrap_or(50);
    assert!(
        groups >= 10,
        "the 10 percent case must have at least one failed page"
    );
    let mut server = sharing_server();
    server.configure_rate_limits(1_000_000, 1_000_000, Duration::from_secs(60));
    let owner_token = login(&mut server, "owner@workspace.local");
    let recipient_token = login(&mut server, "editor@workspace.local");
    let mut client = Client::with_token(server, owner_token.clone());
    let owner_store = MemoryCredentialStore::default();
    let recipient_store = MemoryCredentialStore::default();
    let setup = initialize_e2ee_workspace(&mut client, WORKSPACE, "m-owner", &owner_store).unwrap();
    SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), recipient_token.clone());
    SharingSession::new(&mut client, &recipient_store, WORKSPACE, RECIPIENT)
        .enable()
        .unwrap();
    let mut client = Client::with_token(client.into_inner(), owner_token.clone());
    for index in 0..groups {
        let id = format!("perf-page-{index}");
        let page = Page::new(&id, format!("Catalog page {index}"), "");
        let key = derive_page_key(&setup.content_key, WORKSPACE, &id).unwrap();
        let record = client
            .put_e2ee_page_v2(
                &id,
                &EncryptedE2eePageInput {
                    blob: encrypt_page_content(&page, &key, WORKSPACE).unwrap(),
                    expected_revision: Some(0),
                },
            )
            .unwrap();
        SharingSession::new(&mut client, &owner_store, WORKSPACE, "m-owner")
            .set_permission(
                &page,
                record.revision,
                PermissionChange::Set {
                    member_id: RECIPIENT.into(),
                    access: Access::View,
                },
            )
            .unwrap();
        // A share consumes one KeyPackage. Replenish it without joining any
        // group so every sample starts from the same recipient checkpoint.
        let mut recipient_client = Client::with_token(client.into_inner(), recipient_token.clone());
        SharingSession::new(
            &mut recipient_client,
            &recipient_store,
            WORKSPACE,
            RECIPIENT,
        )
        .enable()
        .unwrap();
        client = Client::with_token(recipient_client.into_inner(), owner_token.clone());
    }

    let recipient = load_active_device_identity(&recipient_store, WORKSPACE, RECIPIENT)
        .unwrap()
        .unwrap();
    let initial_device = load_mls_device(&recipient_store, recipient).unwrap();
    let recipient = initial_device.identity();

    let mut client = Client::with_token(
        CatalogTransport {
            server: client.into_inner(),
            fail_every: None,
        },
        recipient_token,
    );
    for failure_percent in [0usize, 10, 50] {
        let fail_every = 100usize.checked_div(failure_percent);
        client.api_mut().fail_every = fail_every;
        let expected_failure =
            |index: usize| fail_every.is_some_and(|step| (index + 1).is_multiple_of(step));
        let failures = (0..groups).filter(|&index| expected_failure(index)).count();
        let mut cold = Vec::with_capacity(SAMPLES);
        let mut warm = Vec::with_capacity(SAMPLES);
        for sample in 0..=SAMPLES {
            let sample_store = MemoryCredentialStore::default();
            store_device_identity(&sample_store, recipient).unwrap();
            store_active_device_id(&sample_store, WORKSPACE, RECIPIENT, &recipient.device_id)
                .unwrap();
            store_mls_device(&sample_store, &initial_device).unwrap();
            let mut session = SharingSession::new(&mut client, &sample_store, WORKSPACE, RECIPIENT);
            let started = Instant::now();
            let catalog = session.refresh().unwrap();
            let elapsed = started.elapsed();

            assert_eq!(catalog.pages.len(), groups - failures);
            assert_eq!(catalog.issues.len(), failures);
            let mut seen = std::collections::BTreeSet::new();
            for draft in catalog.pages {
                let index = page_index(&draft.page.id);
                assert!(!expected_failure(index));
                assert_eq!(draft.page.title, format!("Catalog page {index}"));
                assert!(seen.insert(index));
            }
            for issue in catalog.issues {
                let index = page_index(&issue.page_id);
                assert!(expected_failure(index));
                assert_eq!(issue.state, EncryptedPageState::RecoveryRequired);
                assert!(seen.insert(index));
            }
            assert_eq!(
                seen.into_iter().collect::<Vec<_>>(),
                (0..groups).collect::<Vec<_>>()
            );
            if sample > 0 {
                cold.push(elapsed);
            }
            if failures == 0 {
                let started = Instant::now();
                let reopened =
                    SharingSession::new(&mut client, &sample_store, WORKSPACE, RECIPIENT)
                        .refresh()
                        .unwrap();
                let elapsed = started.elapsed();
                assert!(reopened.issues.is_empty());
                assert_eq!(reopened.pages.len(), groups);
                if sample > 0 {
                    warm.push(elapsed);
                }
            }
        }
        report(&format!("cold, {failures}/{groups} pruned"), groups, cold);
        if failures == 0 {
            report("warm, healthy catalog", groups, warm);
        }
    }
}
