//! SQLite store and JSON migration tests (spec-039).

mod common;

use ion_of_notes::app;
use ion_of_notes::auth::{
    Account, AuthStore, NoAuthStore, Session, hash_password, hash_token, new_session_token,
};
use ion_of_notes::collab::CollabState;
use ion_of_notes::model::{Block, BlockInput, BlockKind, Page, RichText, Workspace, now_iso};
use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};
use ion_of_notes::store::{SnapshotStore, SqliteStore, save, save_collab};

#[test]
fn sqlite_obeys_collaboration_history_contract() {
    let path = common::temp_path("sqlite-history-contract", "sqlite3");
    common::remove(&path);
    common::history_contract::assert_history_contract(|| SqliteStore::open(&path).unwrap());
    common::remove(&path);
}

#[test]
fn sqlite_desktop_catalog_roundtrips_active_and_inactive_workspaces() {
    use ion_of_notes::model::WorkspaceCatalog;

    let path = common::temp_path("sqlite-desktop-catalog", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    let mut active = Workspace::seed("Active desktop workspace");
    active.settings.id = "active-desktop".into();
    let mut inactive = Workspace::seed("Inactive desktop workspace");
    inactive.settings.id = "inactive-desktop".into();
    inactive.page_mut("p-home").unwrap().title = "Inactive preserved".into();

    let collab = CollabState::new();
    store.persist_workspace(&active).unwrap();
    store.persist_collab(&collab).unwrap();
    let mut catalog = WorkspaceCatalog::new(active.clone());
    assert!(catalog.add(inactive.clone()));
    assert!(catalog.switch("active-desktop"));
    store.save_desktop_catalog(&catalog).unwrap();

    let loaded = store
        .load_desktop_catalog()
        .unwrap()
        .expect("desktop catalog");
    assert_eq!(loaded.active_id, "active-desktop");
    assert_eq!(loaded.active(), Some(&active));
    assert!(loaded.workspaces.contains(&inactive));

    store.persist_workspace(&inactive).unwrap();
    assert!(catalog.switch("inactive-desktop"));
    store.save_desktop_catalog(&catalog).unwrap();
    let switched = store
        .load_desktop_catalog()
        .unwrap()
        .expect("switched catalog");
    assert_eq!(switched.active_id, "inactive-desktop");
    assert_eq!(
        switched.active().unwrap().page("p-home").unwrap().title,
        "Inactive preserved"
    );
    assert!(switched.workspaces.contains(&active));

    drop(store);
    common::remove(&path);
}

#[test]
fn sqlite_incremental_writer_reconciles_history_after_another_connection_commits() {
    let path = common::temp_path("sqlite-external-history-commit", "sqlite3");
    let first_writer = SqliteStore::open(&path).unwrap();
    let second_writer = SqliteStore::open(&path).unwrap();
    let mut original = CollabState::new();
    original.record_version(&Page::new("page", "Original content", ""), "m-owner");
    first_writer.persist_collab(&original).unwrap();
    first_writer.persist_collab(&original).unwrap();

    second_writer.persist_collab(&CollabState::new()).unwrap();
    let mut replacement = CollabState::new();
    replacement.record_version(&Page::new("page", "New content", ""), "m-owner");
    second_writer.persist_collab(&replacement).unwrap();
    assert!(first_writer.persist_collab(&original).is_err());
    assert_eq!(first_writer.load_collab().unwrap().unwrap(), replacement);
    first_writer.persist_collab(&replacement).unwrap();
    drop(first_writer);
    drop(second_writer);

    let reopened = SqliteStore::open(&path).unwrap();
    assert_eq!(reopened.load_collab().unwrap().unwrap(), replacement);
    drop(reopened);
    common::remove(&path);
}

#[test]
fn workspace_and_collab_roundtrip_through_sqlite() {
    let path = common::temp_path("sqlite", "sqlite3");
    let workspace = Workspace::seed("sqlite-tests");
    let collab = CollabState::new();

    let store = SqliteStore::open(&path).expect("open");
    store.persist_workspace(&workspace).expect("workspace");
    store.persist_collab(&collab).expect("collab");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");
    assert_eq!(
        reopened.load_workspace().expect("load").expect("workspace"),
        workspace
    );
    assert_eq!(
        reopened.load_collab().expect("load").expect("collab"),
        collab
    );

    common::remove(&path);
}

#[test]
fn sqlite_collaboration_read_observes_one_commit_during_concurrent_writes() {
    use std::sync::Barrier;

    let path = common::temp_path("concurrent-sqlite-collab", "sqlite3");
    let reader = SqliteStore::open(&path).unwrap();
    let writer = SqliteStore::open(&path).unwrap();
    let mut first = CollabState::new();
    first.members[0].name = "First metadata ".repeat(8_192);
    first.record_version(&Page::new("first", "First history", ""), "m-owner");
    let mut second = CollabState::new();
    second.members[0].name = "Second metadata ".repeat(8_192);
    second.record_version(&Page::new("second", "Second history", ""), "m-owner");
    writer.persist_collab(&first).unwrap();

    let start = Barrier::new(2);
    let consistent = std::thread::scope(|scope| {
        let write_thread = scope.spawn(|| {
            start.wait();
            for state in [&second, &first].into_iter().cycle().take(100) {
                writer.persist_collab(state).unwrap();
            }
        });
        start.wait();
        let consistent = (0..100).all(|_| {
            let state = reader.load_collab().unwrap().unwrap();
            state == first || state == second
        });
        write_thread.join().unwrap();
        consistent
    });
    drop(reader);
    drop(writer);
    common::remove(&path);
    assert!(
        consistent,
        "a read combined metadata and history from different commits"
    );
}

#[test]
fn sqlite_history_retry_is_idempotent_and_conflicts_preserve_the_durable_snapshot() {
    let path = common::temp_path("immutable-sqlite-history", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    let page = Page::new("page-a", "Original title", "");
    let mut original = CollabState::new();
    original.record_version(&page, "m-owner");
    store.persist_collab(&original).unwrap();
    store.persist_collab(&original).unwrap();

    let mut edited_page = page.clone();
    edited_page
        .blocks
        .push(Block::new("body", BlockKind::Paragraph, "Revised body"));
    let mut edited_history = CollabState::new();
    edited_history.record_version(&edited_page, "m-owner");

    let mut different_title = original.versions[0].clone();
    different_title.title = "Different title".into();
    let mut different_actor = original.versions[0].clone();
    different_actor.actor = "m-guest".into();
    let mut different_timestamp = original.versions[0].clone();
    different_timestamp.updated_at = "2026-01-01T00:00:00Z".into();
    let mut different_body = original.versions[0].clone();
    different_body.snapshot = edited_history.versions[0].snapshot.clone();

    for revision in [
        different_title,
        different_actor,
        different_timestamp,
        different_body,
    ] {
        let mut incoming = original.clone();
        incoming.versions[0] = revision;
        incoming.record_version(&Page::new("page-b", "Also added", ""), "m-owner");
        let error = store
            .persist_collab(&incoming)
            .expect_err("reject revision conflict");
        assert!(error.to_string().contains("page-a"));
    }
    let mut duplicate = original.clone();
    duplicate.versions.push(original.versions[0].clone());
    assert!(store.persist_collab(&duplicate).is_err());

    drop(store);
    let reopened = SqliteStore::open(&path).unwrap();
    assert_eq!(reopened.load_collab().unwrap().unwrap(), original);
    drop(reopened);
    common::remove(&path);
}

#[test]
fn collaboration_versions_persist_incrementally_and_migrate_legacy_json() {
    let path = common::temp_path("sqlite-versions", "sqlite3");
    let store = SqliteStore::open(&path).expect("open");
    let page_a = Page::new("page-a", "Page A", "");
    let page_b = Page::new("page-b", "Page B", "");
    let mut collab = CollabState::new();
    collab.record_version(&page_a, "m-owner");
    collab.record_version(&page_a, "m-owner");
    collab.record_version(&page_b, "m-owner");
    store.persist_collab(&collab).expect("persist");
    let raw = || rusqlite::Connection::open(&path).unwrap();
    let count = || -> i64 {
        raw()
            .query_row("SELECT COUNT(*) FROM collab_versions", [], |row| row.get(0))
            .unwrap()
    };
    let metadata_json = || -> String {
        raw()
            .query_row("SELECT json FROM collab WHERE id = 1", [], |row| row.get(0))
            .unwrap()
    };
    assert_eq!(count(), 3);
    assert!(
        !metadata_json().contains("\"snapshot\""),
        "history snapshots must live in version rows, not the metadata document"
    );
    let loaded = store.load_collab().unwrap().unwrap();
    assert_eq!(loaded, collab);

    let before_ids: Vec<(String, i64, i64)> = {
        let connection = raw();
        let mut statement = connection
            .prepare("SELECT page_id, version, id FROM collab_versions ORDER BY id")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let mut page_a_v3 = page_a.clone();
    page_a_v3.title = "Page A revision 3".into();
    collab.record_version(&page_a_v3, "m-owner");
    store.persist_collab(&collab).expect("incremental persist");
    assert_eq!(count(), 4);
    let after_ids: Vec<(String, i64, i64)> = {
        let connection = raw();
        let mut statement = connection
            .prepare("SELECT page_id, version, id FROM collab_versions ORDER BY id")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(after_ids[..before_ids.len()], before_ids);
    assert_eq!(after_ids.len(), 4);
    assert_eq!(store.load_collab().unwrap().unwrap(), collab);

    for revision in 4..=51 {
        let mut page = page_a.clone();
        page.title = format!("Page A revision {revision}");
        collab.record_version(&page, "m-owner");
    }
    store.persist_collab(&collab).expect("pruned persist");
    assert_eq!(count(), 51, "50 retained versions for A plus 1 for B");
    assert_eq!(store.load_collab().unwrap().unwrap(), collab);
    drop(store);

    let legacy_path = common::temp_path("sqlite-versions-legacy", "sqlite3");
    let legacy_store = SqliteStore::open(&legacy_path).expect("open legacy");
    legacy_store
        .persist_collab(&CollabState::new())
        .expect("seed schema");
    drop(legacy_store);
    let mut legacy = CollabState::new();
    legacy.record_version(&page_a, "m-owner");
    legacy.record_version(&page_b, "m-owner");
    let legacy_json = serde_json::to_string(&legacy).unwrap();
    {
        let connection = rusqlite::Connection::open(&legacy_path).unwrap();
        connection
            .execute(
                "UPDATE collab SET json = ?1 WHERE id = 1",
                rusqlite::params![legacy_json],
            )
            .unwrap();
    }
    let reopened = SqliteStore::open(&legacy_path).expect("reopen legacy");
    assert_eq!(reopened.load_collab().unwrap().unwrap(), legacy);
    let mut conflicting_migration = legacy.clone();
    conflicting_migration.versions[0].title = "Conflicting legacy title".into();
    assert!(reopened.persist_collab(&conflicting_migration).is_err());
    drop(reopened);
    let reopened = SqliteStore::open(&legacy_path).expect("reopen after rejected migration");
    assert_eq!(reopened.load_collab().unwrap().unwrap(), legacy);
    reopened.persist_collab(&legacy).expect("migrate legacy");
    let version_count: i64 = rusqlite::Connection::open(&legacy_path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM collab_versions", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version_count, 2);
    let meta: String = rusqlite::Connection::open(&legacy_path)
        .unwrap()
        .query_row("SELECT json FROM collab WHERE id = 1", [], |row| row.get(0))
        .unwrap();
    assert!(!meta.contains("\"snapshot\""));
    drop(reopened);

    common::remove(&path);
    common::remove(&legacy_path);
}

#[test]
fn sqlite_joint_snapshot_conflict_rolls_back_workspace_metadata_and_history() {
    let path = common::temp_path("sqlite-history-joint-rollback", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    let workspace = Workspace::seed("Original workspace");
    let mut history = CollabState::new();
    history.record_version(&Page::new("pruned", "Original revision", ""), "m-owner");
    history.record_version(&Page::new("kept", "Immutable revision", ""), "m-owner");
    store.persist_snapshots(&workspace, &history).unwrap();

    let mut changed_workspace = workspace.clone();
    changed_workspace.name = "Uncommitted workspace".into();
    let mut changed_history = history.clone();
    changed_history.versions.remove(0);
    changed_history.versions[0].actor = "conflicting actor".into();
    changed_history.record_version(&Page::new("new", "Uncommitted revision", ""), "m-owner");
    changed_history.versions.rotate_right(1);
    changed_history.members[0].name = "Uncommitted owner".into();
    assert!(
        store
            .persist_snapshots(&changed_workspace, &changed_history)
            .is_err()
    );
    drop(store);

    let reopened = SqliteStore::open(&path).unwrap();
    assert_eq!(reopened.load_workspace().unwrap().unwrap(), workspace);
    assert_eq!(reopened.load_collab().unwrap().unwrap(), history);
    drop(reopened);
    common::remove(&path);
}

#[test]
fn incremental_page_persist_updates_one_page_and_preserves_order() {
    let path = common::temp_path("sqlite-incremental", "sqlite3");
    let mut workspace = Workspace::seed("sqlite-incremental");
    let collab = CollabState::new();
    let store = SqliteStore::open(&path).expect("open");
    store.persist_workspace(&workspace).expect("workspace");
    let page_id = workspace.pages[0].id.clone();
    let order: Vec<String> = workspace.pages.iter().map(|page| page.id.clone()).collect();

    workspace.pages[0].title = "Only this page".to_string();
    store
        .persist_page(&workspace, &collab, &page_id)
        .expect("page");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");
    let loaded = reopened.load_workspace().expect("load").expect("workspace");
    assert_eq!(loaded.pages[0].title, "Only this page");
    assert_eq!(
        loaded
            .pages
            .iter()
            .map(|page| page.id.clone())
            .collect::<Vec<_>>(),
        order
    );
    assert_eq!(loaded.pages.len(), workspace.pages.len());

    let mut workspace = loaded;
    workspace.remove_page(&page_id).expect("remove");
    reopened
        .persist_page(&workspace, &collab, &page_id)
        .expect("delete page");
    drop(reopened);

    let reopened = SqliteStore::open(&path).expect("reopen");
    let loaded = reopened.load_workspace().expect("load").expect("workspace");
    assert!(!loaded.pages.iter().any(|page| page.id == page_id));

    common::remove(&path);
}

#[test]
fn block_persist_updates_one_row_and_roundtrips_nested_children() {
    let path = common::temp_path("sqlite-block", "sqlite3");
    let mut workspace = Workspace::seed("sqlite-blocks");
    let collab = CollabState::new();
    let store = SqliteStore::open(&path).expect("open");
    store
        .persist_snapshots(&workspace, &collab)
        .expect("snapshot");

    workspace
        .block_mut("h2")
        .expect("block")
        .children
        .push(Block::new("h2-child", BlockKind::Paragraph, "Nested child"));
    store
        .persist_page(&workspace, &collab, "p-home")
        .expect("page with nested child");
    workspace.block_mut("h2").expect("block").text = "Changed heading".to_string();
    store
        .persist_block(&workspace, &collab, "p-home", "h2")
        .expect("block write");
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");
    let loaded = reopened.load_workspace().expect("load").expect("workspace");
    let page = loaded.page("p-home").expect("page");
    let block = loaded.block("h2").expect("block");
    assert_eq!(block.text, "Changed heading");
    assert_eq!(block.children.len(), 1);
    assert_eq!(block.children[0].text, "Nested child");
    assert_eq!(
        count_blocks(&page.blocks),
        count_blocks(&workspace.page("p-home").unwrap().blocks)
    );

    let connection = rusqlite::Connection::open(&path).expect("raw");
    let json: String = connection
        .query_row(
            "SELECT json FROM workspace_pages WHERE id = 'p-home'",
            [],
            |row| row.get(0),
        )
        .expect("page row");
    let stored: Page = serde_json::from_str(&json).expect("page json");
    assert!(
        stored.blocks.is_empty(),
        "page rows must not duplicate block JSON"
    );
    let rows: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM workspace_blocks WHERE page_id = 'p-home'",
            [],
            |row| row.get(0),
        )
        .expect("count");
    assert_eq!(rows as usize, count_blocks(&page.blocks));
    common::remove(&path);
}

#[test]
fn page_json_with_blocks_is_migrated_into_block_rows() {
    let path = common::temp_path("sqlite-block-migration", "sqlite3");
    let workspace = Workspace::seed("sqlite-migration");
    let collab = CollabState::new();
    let store = SqliteStore::open(&path).expect("open");
    store
        .persist_snapshots(&workspace, &collab)
        .expect("snapshot");
    drop(store);

    let connection = rusqlite::Connection::open(&path).expect("raw");
    connection
        .execute("DELETE FROM workspace_blocks", [])
        .expect("clear blocks");
    let page_json = serde_json::to_string(workspace.page("p-home").unwrap()).expect("page json");
    connection
        .execute(
            "UPDATE workspace_pages SET json = ?1 WHERE id = 'p-home'",
            [page_json],
        )
        .expect("old page row");
    drop(connection);

    let reopened = SqliteStore::open(&path).expect("reopen");
    let loaded = reopened.load_workspace().expect("load").expect("workspace");
    assert_eq!(
        loaded.page("p-home").unwrap().blocks,
        workspace.page("p-home").unwrap().blocks
    );
    let connection = rusqlite::Connection::open(&path).expect("raw");
    let rows: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM workspace_blocks WHERE page_id = 'p-home'",
            [],
            |row| row.get(0),
        )
        .expect("count");
    assert!(rows > 0);
    common::remove(&path);
}

fn count_blocks(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .map(|block| 1 + count_blocks(&block.children))
        .sum()
}

#[test]
fn v2_block_patch_uses_the_block_write_path() {
    let path = common::temp_path("sqlite-block-api", "sqlite3");
    let workspace = Workspace::seed("sqlite-block-api");
    let collab = CollabState::new();
    let store = SqliteStore::open(&path).expect("open");
    store
        .persist_snapshots(&workspace, &collab)
        .expect("snapshot");
    let mut server = WorkspaceServer::with_stores_and_auth(
        workspace,
        collab,
        store.clone(),
        store.clone(),
        NoAuthStore,
    );
    server.use_snapshot_store(store.clone());
    let input = BlockInput {
        rich_text: vec![RichText::text("Changed through v2")],
        ..BlockInput::default()
    };
    let response = server.handle(&common::v2_request(
        Method::Patch,
        "/api/v2/blocks/h2",
        Some(serde_json::to_string(&input).expect("body")),
    ));
    assert_eq!(response.status, 200);
    drop(server);
    drop(store);

    let reopened = SqliteStore::open(&path).expect("reopen");
    let loaded = reopened.load_workspace().expect("load").expect("workspace");
    let block = loaded.block("h2").expect("block");
    assert_eq!(block.rich_text[0].plain_text(), "Changed through v2");
    common::remove(&path);
}

#[test]
fn accounts_and_sessions_roundtrip_and_prune() {
    let path = common::temp_path("sqlite-auth", "sqlite3");
    let store = SqliteStore::open(&path).expect("open");
    let account = Account {
        id: "account-owner".to_string(),
        member_id: "m-owner".to_string(),
        email: "owner@workspace.local".to_string(),
        password_hash: hash_password("secret").expect("hash"),
        created_at: now_iso(),
    };
    store.upsert_account(&account).expect("account");
    assert_eq!(
        store
            .find_account("OWNER@workspace.local")
            .expect("find")
            .expect("account"),
        account
    );

    let token = new_session_token();
    let session = Session {
        token_hash: hash_token(&token),
        member_id: "m-owner".to_string(),
        created_at: now_iso(),
        expires_at: (jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24)).to_string(),
    };
    store.save_session(&session).expect("session");
    assert_eq!(
        store
            .find_session(&session.token_hash)
            .expect("find")
            .expect("session"),
        session
    );

    store
        .prune_sessions(
            &(jiff::Timestamp::now() + jiff::SignedDuration::from_hours(48)).to_string(),
        )
        .expect("prune");
    assert!(
        store
            .find_session(&session.token_hash)
            .expect("find")
            .is_none()
    );

    common::remove(&path);
}

#[test]
fn empty_sqlite_database_migrates_json_documents() {
    let db = common::temp_path("migration", "sqlite3");
    let workspace_path = common::temp_path("migration-workspace", "json");
    let collab_path = common::temp_path("migration-collab", "json");
    // A reused process id can collide with an artifact from an earlier run;
    // start from a clean database so the migration assertion is deterministic.
    common::remove(&db);
    common::remove(&workspace_path);
    common::remove(&collab_path);
    let workspace = Workspace::seed("migrated");
    let collab = CollabState::new();
    save(&workspace_path, &workspace).expect("save workspace");
    save_collab(&collab_path, &collab).expect("save collab");

    let server = app::build_server_sqlite_at_with_password(
        db.clone(),
        workspace_path.clone(),
        collab_path.clone(),
        Some("test-password"),
    )
    .expect("build");
    drop(server);

    let store = SqliteStore::open(&db).expect("open");
    assert_eq!(
        store.load_workspace().expect("load").expect("workspace"),
        workspace
    );
    assert_eq!(store.load_collab().expect("load").expect("collab"), collab);

    common::remove(&db);
    common::remove(&workspace_path);
    common::remove(&collab_path);
}

#[test]
fn workspace_import_survives_sqlite_restart() {
    let path = common::temp_path("workspace-import", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    let mut server = ion_of_notes::WorkspaceServer::with_stores(
        ion_of_notes::model::Workspace::seed("Import database"),
        ion_of_notes::CollabState::new(),
        store.clone(),
        store.clone(),
    );
    server.use_snapshot_store(store.clone());
    let mut client = ion_of_notes::Client::new(server);
    let page = ion_of_notes::model::Page::new("import-restart", "Persisted import", "");
    client.import_pages(&[page]).unwrap();
    drop(client);
    drop(store);
    let store = SqliteStore::open(&path).unwrap();
    let workspace = store.load_workspace().unwrap().unwrap();
    assert!(workspace.page("p-home").is_some());
    assert_eq!(
        workspace.page("import-restart").unwrap().title,
        "Persisted import"
    );
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn sqlite_projection_delta_loads_only_changed_and_removed_pages() {
    use ion_of_notes::store::{ClusterDocumentStore, ClusterPageMarker};
    let path = common::temp_path("sqlite-projection-delta", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    let mut workspace = Workspace::seed("SQLite projection delta");
    workspace.version = 5;
    let mut collab = CollabState::new();
    collab.version = 2;
    store.persist_snapshots(&workspace, &collab).unwrap();
    let initial = store
        .load_cluster_projection()
        .unwrap()
        .expect("initial projection");
    let page_count = initial.snapshot.workspace.pages.len();
    assert!(page_count >= 2);
    assert_eq!(initial.page_markers.len(), page_count);
    assert!(
        initial
            .page_markers
            .iter()
            .any(|marker| marker.page_id == "p-home")
    );

    let mut next = workspace.clone();
    next.version = 6;
    let home = next.page_mut("p-home").unwrap();
    home.title = "SQLite delta title".into();
    home.blocks[0].text = "SQLite delta body".into();
    let mut next_collab = collab.clone();
    next_collab.version = 3;
    store.persist_page(&next, &next_collab, "p-home").unwrap();

    let delta = store
        .load_cluster_projection_delta(&initial.revisions, &initial.page_markers)
        .unwrap()
        .expect("delta projection");
    assert_eq!(delta.workspace_head.version, 6);
    assert!(delta.workspace_head.pages.is_empty());
    assert_eq!(delta.page_order.len(), page_count);
    assert_eq!(delta.changed_pages.len(), 1);
    assert_eq!(delta.changed_pages[0].page.id, "p-home");
    assert_eq!(delta.changed_pages[0].page.title, "SQLite delta title");
    assert_eq!(
        delta.changed_pages[0].page.blocks[0].text,
        "SQLite delta body"
    );
    assert!(delta.removed_pages.is_empty());
    assert_eq!(delta.revisions.workspace, 6);
    assert_eq!(delta.revisions.collaboration, 3);
    assert_eq!(
        delta.collaboration.as_ref().map(|state| state.version),
        Some(3)
    );

    let mut merged: Vec<ClusterPageMarker> = initial
        .page_markers
        .iter()
        .filter(|marker| !delta.removed_pages.contains(&marker.page_id))
        .cloned()
        .collect();
    for changed in &delta.changed_pages {
        merged.retain(|marker| marker.page_id != changed.page.id);
        merged.push(ClusterPageMarker {
            page_id: changed.page.id.clone(),
            marker: changed.marker.clone(),
        });
    }
    let no_op = store
        .load_cluster_projection_delta(&delta.revisions, &merged)
        .unwrap()
        .expect("no-op delta");
    assert!(no_op.changed_pages.is_empty());
    assert!(no_op.removed_pages.is_empty());
    assert!(no_op.collaboration.is_none());

    let mut removed_workspace = next;
    removed_workspace.version = 7;
    removed_workspace.remove_page("p-home").unwrap();
    let mut removed_collab = next_collab;
    removed_collab.version = 4;
    store
        .persist_snapshots(&removed_workspace, &removed_collab)
        .unwrap();
    let removal = store
        .load_cluster_projection_delta(&delta.revisions, &merged)
        .unwrap()
        .expect("removal delta");
    assert_eq!(removal.removed_pages, vec!["p-home".to_string()]);
    assert!(
        removal
            .changed_pages
            .iter()
            .all(|changed| changed.page.id != "p-home")
    );
    assert_eq!(removal.workspace_head.version, 7);
    drop(store);
    common::remove(&path);
}

#[test]
fn sqlite_page_persist_reuses_unchanged_block_json() {
    let path = common::temp_path("sqlite-page-baseline", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    let workspace = Workspace::seed("SQLite page baseline");
    let collab = CollabState::new();
    store.persist_snapshots(&workspace, &collab).unwrap();
    let page = workspace.page("p-home").unwrap();
    let unchanged_id = page.blocks[1].id.clone();
    let changed_id = page.blocks[0].id.clone();
    let raw = || rusqlite::Connection::open(&path).unwrap();
    let stored_json = |id: &str| -> String {
        raw()
            .query_row(
                "SELECT json FROM workspace_blocks WHERE id = ?1",
                rusqlite::params![id],
                |row| row.get(0),
            )
            .unwrap()
    };
    let preserved = format!("{} ", stored_json(&unchanged_id));
    raw()
        .execute(
            "UPDATE workspace_blocks SET json = ?1 WHERE id = ?2",
            rusqlite::params![preserved, unchanged_id],
        )
        .unwrap();
    let old_changed = stored_json(&changed_id);
    let mut next = workspace.clone();
    next.version += 1;
    next.page_mut("p-home").unwrap().blocks[0].text = "SQLite changed text".into();
    store.persist_page(&next, &collab, "p-home").unwrap();
    assert_eq!(stored_json(&unchanged_id), preserved);
    let changed = stored_json(&changed_id);
    assert_ne!(changed, old_changed);
    assert!(changed.contains("SQLite changed text"));
    let loaded = store.load_workspace().unwrap().unwrap();
    assert_eq!(
        loaded.page("p-home").unwrap().blocks[0].text,
        "SQLite changed text"
    );
    let full_unchanged_id = workspace.page("p-tasks").unwrap().blocks[0].id.clone();
    let full_preserved = format!("{} ", stored_json(&full_unchanged_id));
    raw()
        .execute(
            "UPDATE workspace_blocks SET json = ?1 WHERE id = ?2",
            rusqlite::params![full_preserved, full_unchanged_id],
        )
        .unwrap();
    let mut full = next;
    full.version += 1;
    full.page_mut("p-home").unwrap().blocks[0].text = "SQLite full changed text".into();
    store.persist_snapshots(&full, &collab).unwrap();
    assert_eq!(stored_json(&full_unchanged_id), full_preserved);
    assert!(
        stored_json(&changed_id).contains("SQLite full changed text"),
        "changed block must serialize its new content during a full persist"
    );
    drop(store);
    common::remove(&path);
}

#[test]
fn page_cover_patch_survives_restart_and_legacy_references_still_decode() {
    use ion_of_notes::model::{CoverDesign, CoverGradient, Page};
    let path = common::temp_path("page-cover", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    let mut server = ion_of_notes::WorkspaceServer::with_stores(
        ion_of_notes::model::Workspace::seed("Cover database"),
        ion_of_notes::CollabState::new(),
        store.clone(),
        store.clone(),
    );
    server.use_snapshot_store(store.clone());
    let mut client = ion_of_notes::Client::new(server);
    let mut page = client.get_page("p-home").unwrap();
    let mut legacy = serde_json::to_value(&page).unwrap();
    legacy.as_object_mut().unwrap().remove("cover_focus");
    legacy.as_object_mut().unwrap().remove("cover_design");
    legacy["cover"] = serde_json::json!("asset:old-cover");
    let legacy: Page = serde_json::from_value(legacy).unwrap();
    assert_eq!(legacy.cover_focus, 500);
    assert_eq!(legacy.cover.as_deref(), Some("asset:old-cover"));
    page.cover_design = Some(CoverDesign::Gradient(CoverGradient {
        start: [10, 20, 30],
        end: [180, 160, 140],
        angle: 45,
    }));
    page.cover_focus = 875;
    client.update_page(&page).unwrap();
    drop(client);
    drop(store);
    let store = SqliteStore::open(&path).unwrap();
    let workspace = store.load_workspace().unwrap().unwrap();
    let persisted = workspace.page("p-home").unwrap();
    assert_eq!(persisted.cover_design, page.cover_design);
    assert_eq!(persisted.cover_focus, 875);
    drop(store);
    common::remove(&path);
}

#[test]
fn sqlite_obeys_transactional_snapshot_outcome_contract() {
    let path = common::temp_path("sqlite-transactional-contract", "sqlite3");
    let store = SqliteStore::open(&path).unwrap();
    common::transactional::assert_snapshot_outcome_contract(&store);
    drop(store);
    common::remove(&path);
}

#[test]
fn sqlite_obeys_structural_mutation_contract() {
    use ion_of_notes::model::Page;

    let path = common::temp_path("sqlite-structural-contract", "sqlite3");
    let mut initial = Workspace::seed("sqlite structural contract");
    let mut child = Page::new("child", "Child", "");
    child.parent = Some("p-home".into());
    initial.add_page(child).unwrap();
    let mut grand = Page::new("grand", "Grand", "");
    grand.parent = Some("child".into());
    initial.add_page(grand).unwrap();
    initial.normalize_subpage_lists();
    initial.ensure_data_sources();
    initial.ensure_views();
    initial.sync_revision_digest();
    let collab = CollabState::new();
    let seed = SqliteStore::open(&path).unwrap();
    seed.persist_snapshots(&initial, &collab).unwrap();
    drop(seed);
    let open = || {
        let store = SqliteStore::open(&path).unwrap();
        let workspace = store.load_workspace().unwrap().unwrap();
        let collab = store.load_collab().unwrap().unwrap();
        let mut server =
            WorkspaceServer::with_stores(workspace, collab, store.clone(), store.clone());
        server.use_snapshot_store(store);
        server
    };
    common::transactional::assert_structural_mutation_contract(&initial, open);
    common::remove(&path);
}
