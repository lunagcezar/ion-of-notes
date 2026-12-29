//! E2EE local search/history/export/AI/webhook tests (spec 610).

mod common;

use common::v2_request;
use ion_of_notes::collab::CollabState;
use ion_of_notes::e2ee::{EncryptedLocalStore, export_e2ee_pages};
use ion_of_notes::model::{
    DeviceIdentity, EncryptedE2eePage, EncryptedE2eePageInput, Workspace, WorkspaceContentMode,
    decrypt_page_content, decrypt_workspace_pages, derive_page_key, encrypt_page_content,
    generate_content_key, local_ai_allowed, now_iso, search_e2ee_pages, server_ai_allowed,
};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};
use ion_of_notes::webhooks::{SubscriptionStatus, WebhookEventType, WebhookSubscription};

#[test]
fn e2ee_local_decrypt_search_export_history_and_ai_policy() {
    let workspace_key = generate_content_key().unwrap();
    let workspace_id = "ws-local-features";
    let mut page = Workspace::seed("local features")
        .page("p-home")
        .unwrap()
        .clone();
    page.title = "Project Phoenix secret notes".into();
    let page_key = derive_page_key(&workspace_key, workspace_id, "p-home").unwrap();
    let blob = encrypt_page_content(&page, &page_key, workspace_id).unwrap();
    let record = EncryptedE2eePage {
        page_id: "p-home".into(),
        blob: blob.clone(),
        revision: 1,
        updated_at: now_iso(),
        updated_by: "m-owner".into(),
    };
    let serialized = serde_json::to_string(&record).unwrap();
    assert!(!serialized.contains("Project Phoenix"));

    let decrypted =
        decrypt_workspace_pages(&workspace_key, workspace_id, std::slice::from_ref(&record))
            .expect("decrypt workspace pages");
    assert_eq!(decrypted.len(), 1);
    assert_eq!(decrypted[0].title, "Project Phoenix secret notes");
    let wrong_key = generate_content_key().unwrap();
    assert!(
        decrypt_workspace_pages(&wrong_key, workspace_id, std::slice::from_ref(&record)).is_err()
    );
    assert!(
        decrypt_page_content(
            &blob,
            &derive_page_key(&workspace_key, workspace_id, "p-other").unwrap(),
            workspace_id,
            "p-home",
        )
        .is_err()
    );

    let hits = search_e2ee_pages(
        &workspace_key,
        workspace_id,
        std::slice::from_ref(&record),
        "phoenix",
    )
    .expect("local search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].page_id, "p-home");
    assert!(hits[0].page_title.contains("Project Phoenix"));
    assert!(
        search_e2ee_pages(
            &workspace_key,
            workspace_id,
            std::slice::from_ref(&record),
            "not-present"
        )
        .unwrap()
        .is_empty()
    );
    assert!(
        search_e2ee_pages(
            &wrong_key,
            workspace_id,
            std::slice::from_ref(&record),
            "phoenix"
        )
        .is_err()
    );

    let exported = export_e2ee_pages(
        "E2EE workspace",
        &workspace_key,
        workspace_id,
        std::slice::from_ref(&record),
        &[],
    )
    .expect("client-side export");
    assert!(
        exported
            .iter()
            .any(|file| file.path.ends_with(".md") && file.content.contains("Project Phoenix"))
    );
    assert!(
        !exported
            .iter()
            .any(|file| file.content.contains("ciphertext"))
    );

    let root = common::temp_dir("e2ee-local-history");
    let store = EncryptedLocalStore::new(&root).unwrap();
    let mut old_page = page.clone();
    old_page.title = "Old Phoenix title".into();
    let old_blob = encrypt_page_content(&old_page, &page_key, workspace_id).unwrap();
    store
        .save_history_version(workspace_id, "p-home", 1, &old_blob)
        .unwrap();
    store
        .save_history_version(workspace_id, "p-home", 2, &blob)
        .unwrap();
    assert_eq!(
        store.list_history_versions(workspace_id, "p-home").unwrap(),
        vec![1, 2]
    );
    let loaded_old = store
        .load_history_version(workspace_id, "p-home", 1)
        .unwrap()
        .expect("version 1");
    assert_eq!(
        decrypt_page_content(&loaded_old, &page_key, workspace_id, "p-home")
            .unwrap()
            .title,
        "Old Phoenix title"
    );
    let loaded_new = store
        .load_history_version(workspace_id, "p-home", 2)
        .unwrap()
        .expect("version 2");
    assert_eq!(
        decrypt_page_content(&loaded_new, &page_key, workspace_id, "p-home")
            .unwrap()
            .title,
        page.title
    );
    assert!(store.load_history_version("other-ws", "p-home", 1).is_err());
    let mut all_text = String::new();
    fn scan(path: &std::path::Path, out: &mut String) {
        for entry in std::fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                scan(&entry.path(), out);
            } else {
                out.push_str(&std::fs::read_to_string(entry.path()).unwrap());
            }
        }
    }
    scan(&root, &mut all_text);
    assert!(!all_text.contains("Project Phoenix"));
    assert!(!all_text.contains("Old Phoenix title"));
    let _ = std::fs::remove_dir_all(root);

    assert!(local_ai_allowed(WorkspaceContentMode::Conventional));
    assert!(local_ai_allowed(WorkspaceContentMode::E2ee));
    assert!(server_ai_allowed(WorkspaceContentMode::Conventional, false));
    assert!(!server_ai_allowed(WorkspaceContentMode::E2ee, false));
    assert!(server_ai_allowed(WorkspaceContentMode::E2ee, true));
    let _ = DeviceIdentity::generate("ws", "m", "d", "Device");
}

#[test]
fn e2ee_webhooks_redact_content_and_page_updates_emit_metadata_only() {
    let mut workspace = Workspace::default();
    workspace.name = "E2EE webhooks".into();
    workspace.settings.id = "ws-webhooks".into();
    workspace.settings.content_mode = WorkspaceContentMode::E2ee;
    let mut collab = CollabState::new();
    collab.webhooks.push(WebhookSubscription {
        id: "sub-1".into(),
        url: "https://example.com/hook".into(),
        events: vec![
            WebhookEventType::PageContentUpdated,
            WebhookEventType::PageCreated,
        ],
        verification_token: "verify".into(),
        status: SubscriptionStatus::Active,
        created_at: now_iso(),
    });
    let mut server = WorkspaceServer::new(workspace);
    server.collab.webhooks = collab.webhooks;
    let workspace_key = generate_content_key().unwrap();
    let page_key = derive_page_key(&workspace_key, "ws-webhooks", "p-home").unwrap();
    let mut page = Workspace::seed("webhooks").page("p-home").unwrap().clone();
    page.title = "TOP SECRET WEBHOOK TITLE".into();
    let blob = encrypt_page_content(&page, &page_key, "ws-webhooks").unwrap();
    let input = EncryptedE2eePageInput {
        blob,
        expected_revision: None,
    };
    let response = server.handle(&v2_request(
        Method::Put,
        "/api/v2/e2ee/pages/p-home",
        Some(serde_json::to_string(&input).unwrap()),
    ));
    assert_eq!(response.status, 200, "{}", response.body);
    assert!(!response.body.contains("TOP SECRET WEBHOOK TITLE"));
    let queued = &server.collab.webhook_queue;
    assert!(
        !queued.is_empty(),
        "encrypted page update should emit metadata-only event"
    );
    for event in queued {
        assert_eq!(event.data, "{}");
        assert!(!event.data.contains("TOP SECRET"));
    }
}
