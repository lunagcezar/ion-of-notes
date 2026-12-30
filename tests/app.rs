//! Tests for the application composition root (public API only).
//!
//! The review asks for an `app` / bootstrap layer that connects concrete
//! adapters to the core ports. These tests exercise it through a supplied
//! path so no real user data file is touched (deterministic, DRY helpers).

mod common;

use common::{remove, temp_path};
use ion_of_notes::app::{build_desktop_at, build_desktop_catalog_at_paths, build_server_at};
use ion_of_notes::server::{ApiRequest, Method, RequestTransport};

#[test]
fn build_desktop_at_seeds_and_serves_the_workspace() {
    let path = temp_path("bootstrap-desktop", "json");
    let collab = path.with_extension("collab.json");
    remove(&path);
    remove(&collab);
    let (mut client, workspace) = build_desktop_at(path.clone()).expect("desktop");
    assert!(!workspace.pages.is_empty(), "the demo workspace is seeded");
    assert_eq!(client.workspace().unwrap(), workspace);
    remove(&path);
    remove(&collab);
}

#[test]
fn replace_workspace_moves_the_local_server_to_the_new_snapshot() {
    let path = temp_path("bootstrap-replace", "json");
    let collab = path.with_extension("collab.json");
    remove(&path);
    remove(&collab);
    let (mut client, workspace) = build_desktop_at(path.clone()).expect("desktop");
    let mut second = ion_of_notes::model::Workspace::seed("Second");
    second.settings.id = "second".to_string();
    client.replace_workspace(&second).unwrap();
    let loaded = client.workspace().unwrap();
    assert_eq!(loaded.name, "Second");
    assert_eq!(loaded.settings.id, "second");
    assert_ne!(workspace.name, loaded.name);
    remove(&path);
    remove(&collab);
}

#[test]
fn build_desktop_catalog_at_paths_returns_an_active_catalog() {
    let directory = common::temp_dir("bootstrap-catalog");
    let path = directory.join("workspace.json");
    let collab = path.with_extension("collab.json");
    let catalog_path = path.with_file_name("workspaces.json");
    remove(&path);
    remove(&collab);
    remove(&catalog_path);
    let (mut client, workspace, catalog) =
        build_desktop_catalog_at_paths(path.clone(), collab.clone()).expect("catalog");
    assert_eq!(catalog.summaries().len(), 1);
    assert!(catalog.summaries()[0].active);
    assert_eq!(client.workspace().unwrap().name, workspace.name);
    remove(&path);
    remove(&collab);
    remove(&catalog_path);
}

#[cfg(not(feature = "desktop"))]
#[test]
fn core_build_exposes_the_data_stack_without_the_desktop_ui() {
    fn assert_api<T: RequestTransport>() {}
    assert_api::<ion_of_notes::server::WorkspaceServer>();
    let _ = ion_of_notes::app::build_server;
}

#[test]
fn build_server_at_answers_health() {
    let path = temp_path("bootstrap-server", "json");
    let collab = path.with_extension("collab.json");
    remove(&path);
    remove(&collab);
    let mut server = build_server_at(path.clone()).expect("server");
    let response = server.handle(&ApiRequest::new(Method::Get, "/health", None));
    assert_eq!(response.status, 200);
    remove(&path);
    remove(&collab);
}

#[test]
fn desktop_restart_recovers_the_newer_durable_workspace_after_a_stale_catalog() {
    let folder = common::temp_dir("catalog-restart");
    let path = folder.join("workspace.json");
    let collab = folder.join("collab.json");
    let (mut client, _, _) = build_desktop_catalog_at_paths(path.clone(), collab.clone()).unwrap();

    let mut page = client.get_page("p-home").unwrap();
    page.title = "Edited after the catalog was saved".into();
    client.update_page(&page).unwrap();
    drop(client);

    let (mut client, restored, catalog) = build_desktop_catalog_at_paths(path, collab).unwrap();
    assert_eq!(
        client.get_page("p-home").unwrap().title,
        "Edited after the catalog was saved"
    );
    assert_eq!(catalog.active(), Some(&restored));
    drop(client);
    remove(&folder.join("workspace.json"));
    remove(&folder.join("collab.json"));
    remove(&folder.join("workspaces.json"));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn desktop_restart_does_not_open_another_workspace_or_overwrite_corrupt_content() {
    use ion_of_notes::{model::Workspace, store};

    let folder = common::temp_dir("catalog-recovery");
    let path = folder.join("workspace.json");
    let collab = folder.join("collab.json");
    let catalog = folder.join("workspaces.json");
    let (_, selected, _) = build_desktop_catalog_at_paths(path.clone(), collab.clone()).unwrap();

    let mut other = Workspace::seed("Other workspace");
    other.settings.id = "other-workspace".into();
    other.bump_version();
    store::save(&path, &other).unwrap();
    let (_, restored, _) = build_desktop_catalog_at_paths(path.clone(), collab.clone()).unwrap();
    assert_eq!(restored, selected);
    assert_eq!(store::load(&path).unwrap(), other);

    std::fs::write(&path, b"corrupt workspace").unwrap();
    let Err(error) = build_desktop_catalog_at_paths(path.clone(), collab.clone()) else {
        panic!("a valid catalog should not mask corrupt workspace data");
    };
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(std::fs::read(&path).unwrap(), b"corrupt workspace");

    remove(&path);
    remove(&collab);
    remove(&catalog);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn desktop_session_fallback_has_no_catalog_write_target() {
    use ion_of_notes::app::desktop_session::DesktopSession;

    let directory = common::temp_dir("desktop-session-fallback");
    let catalog = directory.join("workspaces.json");
    std::fs::write(&catalog, b"broken catalog").unwrap();
    let opened = DesktopSession::new(
        directory.join("workspace.json"),
        directory.join("collab.json"),
    )
    .open_local();
    assert!(opened.error.is_some());
    assert!(opened.catalog_path.is_none());
    assert_eq!(std::fs::read(&catalog).unwrap(), b"broken catalog");
    assert_eq!(opened.catalog.active(), Some(&opened.workspace));
    remove(&catalog);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn desktop_catalog_publishes_the_snapshot_only_after_the_store_accepts_it() {
    use ion_of_notes::app::desktop_session::DesktopCatalog;
    use ion_of_notes::{
        model::{Workspace, WorkspaceCatalog},
        store,
    };

    let directory = common::temp_dir("desktop-catalog-publication");
    let parent = directory.join("catalog");
    let path = parent.join("workspaces.json");
    let old = Workspace::seed("Before publication");
    let mut updated = old.clone();
    updated.name = "After publication".into();

    std::fs::write(&parent, b"catalog parent is blocked").unwrap();
    let mut catalog = DesktopCatalog::new(WorkspaceCatalog::new(old.clone()), Some(path.clone()));
    assert!(catalog.persist_active(&updated).is_err());
    assert_eq!(catalog.active(), Some(&old));
    assert!(catalog.save_error().is_some());
    assert!(catalog.retry().is_err());
    assert_eq!(catalog.active(), Some(&old));
    remove(&parent);

    catalog.retry().unwrap();
    assert!(catalog.save_error().is_none());
    assert_eq!(catalog.active(), Some(&updated));
    assert_eq!(
        store::load_catalog_or_seed(&path, &directory.join("unused.json"))
            .unwrap()
            .active(),
        Some(&updated)
    );
    remove(&path);
    std::fs::remove_dir_all(parent).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn catalog_publication_orders_concurrent_revisions_and_keeps_the_latest() {
    use ion_of_notes::app::desktop_session::{CatalogWriter, DesktopCatalog};
    use ion_of_notes::model::{Workspace, WorkspaceCatalog};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let (writer, entered, release) = common::controlled_catalog_writer();
    let writer: Arc<dyn CatalogWriter> = writer;
    let old = Workspace::seed("Before publication");
    let mut catalog = DesktopCatalog::with_writer(
        WorkspaceCatalog::new(old.clone()),
        Some(temp_path("catalog-order", "json")),
        writer,
    );
    let revision = |name: &str| {
        let mut workspace = old.clone();
        workspace.name = name.into();
        workspace
    };

    catalog.submit_active(&revision("Revision 1"));
    assert!(catalog.has_pending_publication());
    catalog.poll_publication();
    let first = entered
        .recv_timeout(Duration::from_secs(5))
        .expect("first catalog publication");
    assert_eq!(first.active().unwrap().name, "Revision 1");
    assert_eq!(catalog.active().unwrap().name, "Before publication");

    catalog.submit_active(&revision("Revision 2"));
    catalog.submit_active(&revision("Revision 3"));
    release
        .send(Err(std::io::Error::other("injected catalog failure")))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let next = loop {
        catalog.poll_publication();
        if let Ok(next) = entered.try_recv() {
            break next;
        }
        assert!(
            Instant::now() < deadline,
            "next revision was not dispatched"
        );
        std::thread::yield_now();
    };
    assert_eq!(
        next.active().unwrap().name,
        "Revision 3",
        "superseded revision was written out of order"
    );
    assert!(catalog.save_error().is_some());
    assert_eq!(catalog.active().unwrap().name, "Before publication");

    release.send(Ok(())).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        catalog.poll_publication();
        if !catalog.has_pending_publication() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "catalog publication did not finish"
        );
        std::thread::yield_now();
    }
    assert!(catalog.save_error().is_none());
    assert_eq!(catalog.active().unwrap().name, "Revision 3");
}

#[test]
fn catalog_retry_runs_asynchronously_without_replacing_the_published_copy() {
    use ion_of_notes::app::desktop_session::{CatalogWriter, DesktopCatalog};
    use ion_of_notes::model::{Workspace, WorkspaceCatalog};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let (writer, entered, release) = common::controlled_catalog_writer();
    let writer: Arc<dyn CatalogWriter> = writer;
    let old = Workspace::seed("Published copy");
    let mut updated = old.clone();
    updated.name = "Unpublished copy".into();
    let mut catalog = DesktopCatalog::with_writer(
        WorkspaceCatalog::new(old.clone()),
        Some(temp_path("catalog-retry", "json")),
        writer,
    );
    let wait_idle = |catalog: &mut DesktopCatalog| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            catalog.poll_publication();
            if !catalog.has_pending_publication() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "catalog publication did not finish"
            );
            std::thread::yield_now();
        }
    };

    catalog.submit_active(&updated);
    catalog.poll_publication();
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("initial catalog write");
    release
        .send(Err(std::io::Error::other("injected catalog failure")))
        .unwrap();
    wait_idle(&mut catalog);
    assert!(catalog.save_error().is_some());
    assert_eq!(catalog.active(), Some(&old));

    catalog.submit_retry();
    assert!(catalog.has_pending_publication());
    catalog.poll_publication();
    entered
        .recv_timeout(Duration::from_secs(5))
        .expect("retried catalog write");
    assert_eq!(
        catalog.active(),
        Some(&old),
        "retry replaced the published copy before acknowledgment"
    );
    release.send(Ok(())).unwrap();
    wait_idle(&mut catalog);
    assert!(catalog.save_error().is_none());
    assert_eq!(catalog.active(), Some(&updated));
}

#[test]
fn session_ownership_represents_unavailable_and_recovery_states_explicitly() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::app::desktop_session::{
        DesktopCatalog, DesktopSessionHandles, SessionOwnership,
    };
    use ion_of_notes::client::Client;
    use ion_of_notes::model::{Workspace, WorkspaceCatalog};
    use ion_of_notes::server::WorkspaceServer;

    let workspace = Workspace::seed("Owned session");
    let client = Client::new(DesktopApi::Local(Box::new(WorkspaceServer::new(
        workspace.clone(),
    ))));
    let catalog = DesktopCatalog::new(WorkspaceCatalog::new(workspace), None);
    let mut ownership =
        SessionOwnership::Available(Box::new(DesktopSessionHandles { client, catalog }));
    assert!(ownership.available().is_some());
    assert_eq!(
        ownership.client_mut().workspace().unwrap().name,
        "Owned session"
    );
    assert!(ownership.catalog().active().is_some());

    for unavailable in [SessionOwnership::InOperation, SessionOwnership::Recovery] {
        assert!(unavailable.available().is_none());
    }
}

#[test]
fn failed_local_storage_is_temporary_and_never_acknowledges_durability() {
    use ion_of_notes::app::DesktopApi;
    use ion_of_notes::app::desktop_session::{DesktopSession, DesktopStorageMode};

    for corrupt_name in ["workspace.json", "workspaces.json", "collab.json"] {
        let directory = common::temp_dir("temporary-local-workspace");
        let session = DesktopSession::new(
            directory.join("workspace.json"),
            directory.join("collab.json"),
        );
        drop(session.open_local());

        let corrupt = directory.join(corrupt_name);
        std::fs::write(&corrupt, b"unreadable profile data").unwrap();
        let mut local = session.open_local();
        assert!(matches!(
            local.storage_mode(),
            DesktopStorageMode::Temporary { .. }
        ));
        assert!(local.catalog_path.is_none());
        let mut page = local.client.get_page("p-home").unwrap();
        page.title = "Recover this edit".into();
        local.client.update_page(&page).unwrap();
        let DesktopApi::Local(server) = local.client.api() else {
            panic!("temporary session must be local")
        };
        assert_eq!(server.flush_persistence().unwrap(), None);

        let recovery = directory.join("recover.json");
        let workspace = local.client.workspace().unwrap();
        session.export_recovery_copy(&workspace, &recovery).unwrap();
        assert_eq!(
            ion_of_notes::store::load(&recovery)
                .unwrap()
                .page("p-home")
                .unwrap()
                .title,
            "Recover this edit"
        );
        assert!(session.export_recovery_copy(&workspace, &corrupt).is_err());
        assert_eq!(std::fs::read(&corrupt).unwrap(), b"unreadable profile data");
        drop(local);
        for name in [
            "workspace.json",
            "workspaces.json",
            "collab.json",
            "recover.json",
        ] {
            remove(&directory.join(name));
        }
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[cfg(feature = "desktop")]
#[test]
fn desktop_snapshot_submission_returns_before_storage_acknowledges_it() {
    use ion_of_notes::app::{DesktopApi, desktop_session::DesktopSession};
    use ion_of_notes::client::Client;
    use ion_of_notes::model::Workspace;
    use ion_of_notes::server::WorkspaceServer;
    use std::sync::mpsc;
    use std::time::Duration;

    let (store, release) = common::paused_workspace_store();
    let initial = Workspace::seed("Before snapshot");
    let mut server = WorkspaceServer::with_store(initial.clone(), store);
    server.enable_async_persistence();
    let (accepted, submitted) = mpsc::channel();
    let (flushed, durable) = mpsc::channel();
    let writer = std::thread::spawn(move || {
        let mut client = Client::new(DesktopApi::Local(Box::new(server)));
        let mut proposed = initial;
        proposed.name = "After snapshot".into();
        let snapshot = DesktopSession::submit_workspace_snapshot(&mut client, proposed).unwrap();
        accepted.send(snapshot).unwrap();
        let DesktopApi::Local(server) = client.api() else {
            unreachable!();
        };
        flushed.send(server.flush_persistence()).unwrap();
    });

    let snapshot = submitted.recv_timeout(Duration::from_secs(2));
    let still_pending = durable.try_recv();
    release.send(()).unwrap();
    let revision = durable
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    writer.join().unwrap();
    let snapshot = snapshot.expect("submission waited for storage");
    assert_eq!(snapshot.name, "After snapshot");
    assert!(matches!(still_pending, Err(mpsc::TryRecvError::Empty)));
    assert_eq!(revision.unwrap().workspace_version, snapshot.version);
}

#[test]
fn desktop_sqlite_seeds_round_trips_and_ignores_legacy_json_files() {
    use ion_of_notes::app::{DesktopApi, build_desktop_catalog_sqlite_at};

    let directory = common::temp_dir("desktop-sqlite-fresh");
    let database = directory.join("ion-of-notes.sqlite3");
    // Even if an old JSON file happens to be present, the SQLite default does
    // not import it; the new profile is seeded independently.
    let legacy_json = directory.join("workspace.json");
    std::fs::write(&legacy_json, b"{\"name\":\"legacy\",\"pages\":[]}").unwrap();

    let (mut client, workspace, catalog) =
        build_desktop_catalog_sqlite_at(database.clone()).expect("SQLite profile");
    assert!(database.exists());
    assert!(
        !workspace.pages.is_empty(),
        "neutral demo workspace is seeded"
    );
    assert_eq!(catalog.active(), Some(&workspace));
    assert_eq!(
        std::fs::read(&legacy_json).unwrap(),
        b"{\"name\":\"legacy\",\"pages\":[]}",
        "SQLite startup must not touch unrelated JSON files"
    );

    let original_title = workspace.page("p-home").unwrap().title.clone();
    let mut page = client.get_page("p-home").unwrap();
    page.title = "SQLite edit".into();
    client.update_page(&page).unwrap();
    if let DesktopApi::Local(server) = client.api_mut() {
        server.flush_persistence().unwrap();
    }
    drop(client);

    let (mut reopened, workspace, reopened_catalog) =
        build_desktop_catalog_sqlite_at(database.clone()).expect("reopen SQLite profile");
    assert_ne!(original_title, "SQLite edit");
    assert_eq!(workspace.page("p-home").unwrap().title, "SQLite edit");
    assert_eq!(
        reopened_catalog
            .active()
            .unwrap()
            .page("p-home")
            .unwrap()
            .title,
        "SQLite edit"
    );
    let _ = reopened.get_page("p-home").unwrap();
    assert_eq!(
        std::fs::read(&legacy_json).unwrap(),
        b"{\"name\":\"legacy\",\"pages\":[]}"
    );

    for path in [
        database,
        directory.join("ion-of-notes.sqlite3-wal"),
        directory.join("ion-of-notes.sqlite3-shm"),
        legacy_json,
    ] {
        let _ = std::fs::remove_file(path);
    }
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn desktop_sqlite_initialization_failure_removes_new_database() {
    use ion_of_notes::app::build_desktop_catalog_sqlite_at;

    let directory = common::temp_dir("desktop-sqlite-rollback");
    // A directory at the database path forces SQLite open to fail.
    let database = directory.join("ion-of-notes.sqlite3");
    std::fs::create_dir(&database).unwrap();
    let result = build_desktop_catalog_sqlite_at(database.clone());
    assert!(result.is_err());
    assert!(database.is_dir(), "pre-existing path must be preserved");

    let directory = common::temp_dir("desktop-sqlite-rollback-file");
    let database = directory.join("ion-of-notes.sqlite3");
    std::fs::write(&database, b"corrupt existing database").unwrap();
    let result = build_desktop_catalog_sqlite_at(database.clone());
    assert!(result.is_err());
    assert_eq!(
        std::fs::read(&database).unwrap(),
        b"corrupt existing database",
        "an existing database is never deleted on open failure"
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn corrupt_desktop_sqlite_can_start_a_separate_persistent_profile() {
    use ion_of_notes::app::{
        DesktopApi,
        desktop_session::{DesktopSession, DesktopStorageMode},
    };

    let directory = common::temp_dir("corrupt-desktop-profile");
    let database = directory.join("ion-of-notes.sqlite3");
    let original = b"unreadable existing database";
    std::fs::write(&database, original).unwrap();
    let uploads = directory.join("uploads");
    std::fs::create_dir(&uploads).unwrap();
    let old_upload = uploads.join("existing-upload");
    std::fs::write(&old_upload, b"existing upload").unwrap();
    let session = || {
        DesktopSession::new_sqlite(
            directory.join("workspace.json"),
            directory.join("collab.json"),
            database.clone(),
        )
    };

    let failed = session().open_local();
    assert!(matches!(
        failed.storage_mode(),
        DesktopStorageMode::Temporary {
            can_start_new_profile: true,
            ..
        }
    ));
    let mut local = session().start_new_local_profile().unwrap();
    assert_eq!(local.storage_mode(), DesktopStorageMode::Persistent);
    let mut page = local.client.get_page("p-home").unwrap();
    page.title = "Saved in the new local profile".into();
    local.client.update_page(&page).unwrap();
    let DesktopApi::Local(server) = local.client.api_mut() else {
        panic!("expected a local server");
    };
    assert_ne!(server.uploads_dir(), uploads);
    server.flush_persistence().unwrap();
    drop(local);

    let mut reopened = session().open_local();
    assert_eq!(reopened.storage_mode(), DesktopStorageMode::Persistent);
    assert_eq!(
        reopened.client.get_page("p-home").unwrap().title,
        page.title
    );
    assert_eq!(std::fs::read(&database).unwrap(), original);
    assert_eq!(std::fs::read(&old_upload).unwrap(), b"existing upload");
    drop(reopened);
    std::fs::remove_dir_all(directory).unwrap();
}

#[cfg(feature = "desktop")]
#[test]
fn desktop_sqlite_session_persists_and_recovers_after_reopen() {
    use ion_of_notes::app::desktop_session::{DesktopSession, DesktopStorageMode};
    use ion_of_notes::model::PageDraft;

    let directory = common::temp_dir("desktop-sqlite-session");
    let workspace_path = directory.join("workspace.json");
    let collab_path = directory.join("collab.json");
    let database = directory.join("ion-of-notes.sqlite3");
    let session = DesktopSession::new_sqlite(
        workspace_path.clone(),
        collab_path.clone(),
        database.clone(),
    );
    let mut local = session.open_local();
    assert!(local.error.is_none(), "{:?}", local.error);
    assert_eq!(local.storage_mode(), DesktopStorageMode::Persistent);
    assert_eq!(local.catalog_path.as_deref(), Some(database.as_path()));
    let page = local
        .client
        .create_page_v2(&PageDraft {
            title: "SQLite session note".into(),
            icon: "S".into(),
            parent: None,
        })
        .unwrap();
    if let ion_of_notes::app::DesktopApi::Local(server) = local.client.api_mut() {
        server.flush_persistence().unwrap();
    }
    let page_id = page.id.clone();
    drop(local);
    assert!(database.exists());

    let reopened =
        DesktopSession::new_sqlite(workspace_path, collab_path, database.clone()).open_local();
    assert!(reopened.error.is_none());
    assert_eq!(
        reopened.workspace.page(&page_id).unwrap().title,
        "SQLite session note"
    );
    drop(reopened);

    std::fs::write(&database, b"corrupt sqlite database").unwrap();
    let corrupt = DesktopSession::new_sqlite(
        directory.join("workspace.json"),
        directory.join("collab.json"),
        database.clone(),
    )
    .open_local();
    assert!(corrupt.error.is_some());
    assert!(matches!(
        corrupt.storage_mode(),
        DesktopStorageMode::Temporary { .. }
    ));
    assert_eq!(
        std::fs::read(&database).unwrap(),
        b"corrupt sqlite database"
    );
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn synchronous_workspace_replace_reports_a_failed_full_write() {
    use ion_of_notes::client::Client;
    use ion_of_notes::model::Workspace;
    use ion_of_notes::server::WorkspaceServer;
    use ion_of_notes::store::WorkspaceStore;

    struct FailingStore;
    impl WorkspaceStore for FailingStore {
        fn persist(&self, _: &Workspace) -> std::io::Result<()> {
            Err(std::io::Error::other("rejected full workspace write"))
        }
    }

    let initial = Workspace::seed("Before snapshot");
    let mut server = WorkspaceServer::with_store(initial.clone(), FailingStore);
    server.enable_async_persistence();
    let mut client = Client::new(server);
    let mut replacement = initial.clone();
    replacement.name = "Rejected snapshot".into();
    let error = client.replace_workspace(&replacement).unwrap_err();
    assert!(error.to_string().contains("rejected full workspace write"));
    assert_eq!(client.workspace().unwrap(), initial);
}
