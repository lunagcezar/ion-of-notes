//! Integration tests for the collaboration domain and the decided API
//! (public API only, following the Red -> Green -> Refactor discipline).

use ion_of_notes::client::Client;
use ion_of_notes::collab::{
    Access, ChangeOp, CollabState, MAX_CHANGES, MAX_VERSIONS_PER_PAGE, MemberDraft, Role, Share,
    export_tree, general_access, page_markdown, people_csv, people_markdown, realtime_contract,
};
use ion_of_notes::model::{Block, BlockKind, Page, PageDraft, TableRow, Workspace};
use ion_of_notes::server::WorkspaceServer;

#[test]
fn roles_and_access_have_stable_labels() {
    assert_eq!(Role::Owner.label(), "Workspace owner");
    assert_eq!(Role::Guest.label(), "Guest");
    assert_eq!(Access::Full.label(), "Full access");
    assert_eq!(Access::View.label(), "Can view");
    assert!(Access::Full.can_write());
    assert!(Access::Edit.can_write());
    assert!(!Access::View.can_write());
    assert!(!Access::None.can_write());
}

#[test]
fn seeded_state_has_one_owner_and_general_full_access() {
    let state = CollabState::new();
    assert_eq!(state.members.len(), 3);
    assert_eq!(state.owner_id(), "m-owner");
    assert_eq!(state.members[0].role, Role::Owner);
    // The general "everyone" share grants full access by default.
    assert!(state.can_write("any-page", "anyone"));
}

#[test]
fn invite_adds_a_member_and_access_resolves_most_specific_first() {
    let mut state = CollabState::new();
    let member = state.invite(MemberDraft {
        name: "New Person".to_string(),
        email: "new@workspace.local".to_string(),
        role: Role::Guest,
    });
    assert_eq!(member.role, Role::Guest);
    assert_eq!(state.members.len(), 4);

    state.set_access(Share {
        page_id: "p1".to_string(),
        subject: member.id.clone(),
        access: Access::View,
    });
    assert_eq!(state.access_for("p1", &member.id), Access::View);
    assert!(!state.can_write("p1", &member.id));
    // An unrelated subject still inherits the workspace-general rule.
    assert!(state.can_write("p1", "stranger"));

    // Upserting the same (page, subject) grant replaces it, never duplicates.
    state.set_access(Share {
        page_id: "p1".to_string(),
        subject: member.id.clone(),
        access: Access::Full,
    });
    assert_eq!(
        state
            .shares_for("p1")
            .iter()
            .filter(|s| s.subject == member.id)
            .count(),
        1
    );
    assert!(state.can_write("p1", &member.id));
}

#[test]
fn sync_log_returns_only_changes_after_the_cursor() {
    let mut state = CollabState::new();
    state.record(ChangeOp::Create, "p1", "m-owner");
    state.record(ChangeOp::Update, "p1", "m-owner");
    let batch = state.changes_since(0);
    assert_eq!(batch.changes.len(), 2);
    assert_eq!(batch.cursor, 2);
    assert_eq!(batch.changes[0].op, ChangeOp::Create);
    assert_eq!(state.changes_since(1).changes.len(), 1);
    assert!(state.changes_since(batch.cursor).changes.is_empty());
}

#[test]
fn a_cursor_older_than_the_retained_log_requires_a_full_resync() {
    let mut state = CollabState::new();
    for _ in 0..=MAX_CHANGES {
        state.record(ChangeOp::Update, "p-home", "m-owner");
    }
    let stale = state.changes_since(0);
    assert!(stale.reset_required, "cursor 0 is outside the retained log");
    assert_eq!(stale.oldest_seq, Some(2));
    assert!(!stale.changes.is_empty());

    let current = state.changes_since(stale.cursor);
    assert!(!current.reset_required);
    assert!(current.changes.is_empty());
}

#[test]
fn general_access_prefers_page_rules_then_workspace_rules() {
    let shares = vec![
        Share {
            page_id: "*".to_string(),
            subject: "Everyone at workspace".to_string(),
            access: Access::View,
        },
        Share {
            page_id: "p1".to_string(),
            subject: "Everyone at workspace".to_string(),
            access: Access::Edit,
        },
    ];
    assert_eq!(general_access(&shares, "p1"), Access::Edit);
    assert_eq!(general_access(&shares, "p2"), Access::View);
    assert_eq!(general_access(&[], "p1"), Access::None);
}

#[test]
fn version_retention_keeps_the_newest_snapshots_per_page() {
    let mut state = CollabState::new();
    let mut page = Page::new("p-retain", "Retain", "R");
    let total = MAX_VERSIONS_PER_PAGE + 5;
    for index in 0..total {
        page.title = format!("revision {index}");
        state.record_version(&page, "m-owner");
    }

    let versions = state.versions_for("p-retain");
    assert_eq!(versions.len(), MAX_VERSIONS_PER_PAGE);
    assert_eq!(versions[0].version, total as u64);
    assert_eq!(versions.last().unwrap().version, 6);

    let other = Page::new("p-other", "Other", "O");
    state.record_version(&other, "m-owner");
    assert_eq!(state.versions_for("p-other").len(), 1);
}

#[test]
fn page_markdown_renders_block_kinds_and_table_rows() {
    let mut page = Page::new("x", "Doc", "D");
    page.blocks = vec![
        Block::new("b1", BlockKind::Heading1, "Title"),
        Block::new("b2", BlockKind::Todo, "Task"),
        Block::new("b3", BlockKind::Divider, ""),
    ];
    page.rows = vec![TableRow::new("r", "Row", "Done", "Ava", "Nov")];
    let md = page_markdown(&page);
    assert!(md.starts_with("# Doc"));
    assert!(md.contains("# Title"));
    assert!(md.contains("- [ ] Task"));
    assert!(md.contains("---"));
    assert!(md.contains("| Name | Status | Assignee | Due |"));
    assert!(md.contains("| Row | Done | Ava | Nov |"));
}

#[test]
fn people_files_record_membership_and_view_definition() {
    let members = CollabState::new().members;
    let csv = people_csv(&members);
    assert!(csv.starts_with("Name,Email,Membership Type"));
    assert!(csv.contains("Workspace owner"));
    assert!(csv.contains("alex@workspace.local"));

    let md = people_markdown(&members);
    assert!(md.starts_with("# People"));
    assert!(md.contains("People_all.csv"));
    assert!(md.contains("filters:"));
    assert!(md.contains("Name: ascending"));
    assert!(md.contains("%20"));
}

#[test]
fn export_tree_has_folder_pages_child_links_and_a_people_folder() {
    let workspace = Workspace::seed("demo");
    let members = CollabState::new().members;
    let files = export_tree(&workspace, &members);

    // The workspace root "folder" page links to every top-level page.
    let root = files
        .iter()
        .find(|f| f.path == "demo workspace.md")
        .expect("root folder page");
    assert!(root.content.starts_with("# demo"));
    assert!(root.content.contains("[Home]"));

    // A page with children links to them inside its own markdown ("folder page").
    let projects = files
        .iter()
        .find(|f| f.path == "demo/Projects p-projects.md")
        .expect("Projects folder page");
    assert!(projects.content.contains("[Tasks]"));
    assert!(
        files
            .iter()
            .any(|f| f.path == "demo/Projects/Tasks p-tasks.md")
    );

    // People folder: folder markdown, companion CSV, and one file per member.
    assert!(files.iter().any(|f| f.path == "People.md"));
    assert!(files.iter().any(|f| f.path == "People_all.csv"));
    let owner = files
        .iter()
        .find(|f| f.path.ends_with("m-owner.md"))
        .expect("owner person file");
    assert!(owner.content.contains("Membership Type: Workspace owner"));
    assert!(owner.content.contains("Person: Workspace Owner"));
}

#[test]
fn realtime_contract_describes_a_websocket_crdt_channel() {
    let contract = realtime_contract();
    assert!(contract.transport.contains("WebSocket"));
    assert!(contract.channel.contains("/ws/workspace/"));
    assert!(contract.events.contains(&"edit".to_string()));
    assert!(contract.conflict_resolution.contains("CRDT"));
}

#[test]
fn collaborative_api_roundtrip_through_the_client() {
    let mut client = Client::new(WorkspaceServer::new(Workspace::seed("collab")));

    let before = client.list_members().unwrap();
    assert!(!before.is_empty());
    let invited = client
        .invite_member(&MemberDraft {
            name: "Invited Guest".to_string(),
            email: "invited@workspace.local".to_string(),
            role: Role::Guest,
        })
        .unwrap();
    assert_eq!(invited.name, "Invited Guest");
    assert_eq!(client.list_members().unwrap().len(), before.len() + 1);

    let share = Share {
        page_id: "p-home".to_string(),
        subject: invited.id.clone(),
        access: Access::View,
    };
    client.set_share(&share).unwrap();
    let shares = client.list_shares(Some("p-home")).unwrap();
    assert!(
        shares
            .iter()
            .any(|s| s.subject == invited.id && s.access == Access::View)
    );

    // An edit is reflected in the versioned sync log, and the cursor catches up.
    let page = client
        .create_page(&PageDraft {
            title: "Synced document".to_string(),
            icon: "S".to_string(),
            parent: None,
        })
        .unwrap();
    let batch = client.sync(0).unwrap();
    assert!(!batch.changes.is_empty());
    assert!(batch.changes.iter().any(|c| c.page_id == page.id));
    assert!(client.sync(batch.cursor).unwrap().changes.is_empty());

    let files = client.export_tree().unwrap();
    assert!(files.iter().any(|f| f.path == "People.md"));
    assert!(files.iter().any(|f| f.path.ends_with("_all.csv")));

    assert!(
        client
            .realtime_contract()
            .unwrap()
            .transport
            .contains("WebSocket")
    );
}

#[test]
fn empty_member_draft_is_rejected_by_the_server() {
    use ion_of_notes::server::{ApiRequest, Method, RequestTransport};
    let mut server = WorkspaceServer::new(Workspace::new("x"));
    let response = server.handle(&ApiRequest::new(
        Method::Post,
        "/api/members",
        Some("{\"name\":\"\",\"email\":\"\",\"role\":\"Guest\"}".to_string()),
    ));
    assert_eq!(response.status, 400);
}

#[test]
fn workspace_content_export_uses_portable_page_paths_and_excludes_people() {
    let mut workspace = ion_of_notes::model::Workspace::new("A/B");
    workspace
        .add_page(ion_of_notes::model::Page::new("p", "Ideas: 2027", ""))
        .unwrap();
    let files = ion_of_notes::collab::export_workspace_content(&workspace);
    assert_eq!(files.len(), 2);
    assert!(files.iter().any(|file| file.path == "A_B/Ideas_ 2027 p.md"));
}

#[test]
fn workspace_registration_policy_matches_the_whole_normalized_domain() {
    use ion_of_notes::model::{WorkspaceSettings, normalize_email_domain};
    assert_eq!(
        normalize_email_domain(" EXAMPLE.com ").as_deref(),
        Some("example.com")
    );
    assert_eq!(normalize_email_domain("someone@example.com"), None);
    let mut settings = WorkspaceSettings::default();
    assert!(settings.allows_registration("member@elsewhere.test"));
    settings.allowed_domains = vec!["example.com".to_string()];
    assert!(settings.allows_registration("member@EXAMPLE.COM"));
    assert!(!settings.allows_registration("member@notexample.com"));
    assert!(!settings.allows_registration("member@sub.example.com"));
}

#[test]
fn queued_collaboration_shares_immutable_history_and_preserves_json() {
    let mut state = CollabState::new();
    let mut page = Page::new("immutable", "Original", "");
    page.blocks = vec![Block::new(
        "body",
        BlockKind::Paragraph,
        "body".repeat(1_024),
    )];
    state.record_version(&page, "m-owner");

    let queued = state.clone();
    let original = &state.versions[0].snapshot;
    let saved = &queued.versions[0].snapshot;
    assert!(std::sync::Arc::ptr_eq(original, saved));
    page.title = "Edited after enqueue".into();
    state.record_version(&page, "m-owner");
    assert_eq!(queued.versions.len(), 1);

    let live = saved.restore_page().unwrap();
    assert_eq!(live.title, "Original");
    assert_eq!(live.blocks[0].text.as_ptr(), page.blocks[0].text.as_ptr());

    let encoded = saved.encoded().unwrap();
    assert_eq!(
        serde_json::from_str::<Page>(encoded).unwrap().title,
        "Original"
    );
    let value = serde_json::to_value(&queued).unwrap();
    let body = value["versions"][0]["snapshot"].as_str().unwrap();
    assert_eq!(body, encoded);
    assert_eq!(
        serde_json::from_str::<Page>(body).unwrap().title,
        "Original"
    );
    let stored = serde_json::from_value::<CollabState>(value).unwrap();
    assert_eq!(stored.versions[0].snapshot.restore_page().unwrap(), live);
    assert_eq!(stored, queued);
}

#[test]
fn history_snapshot_keeps_raw_legacy_json_and_reports_restore_errors() {
    let mut state = CollabState::new();
    state.record_version(&Page::new("legacy", "Legacy snapshot", ""), "m-owner");
    let mut value = serde_json::to_value(&state).unwrap();
    value["versions"][0]["snapshot"] = serde_json::json!("not a page document");
    let stored: CollabState = serde_json::from_value(value).unwrap();
    let snapshot = &stored.versions[0].snapshot;

    assert!(snapshot.restore_page().is_err());
    assert_eq!(snapshot.encoded().unwrap(), "not a page document");
    assert!(serde_json::to_value(&stored).is_ok());
    assert!(!stored.versions[0].snapshot.encoded().unwrap().is_empty());
}
