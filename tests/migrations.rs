mod common;

use ion_of_notes::model::Workspace;
use ion_of_notes::store::{SqliteStore, WorkspaceStore};

fn schema_version(path: &std::path::Path) -> u32 {
    let connection = rusqlite::Connection::open(path).unwrap();
    connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn sqlite_legacy_schema_upgrades_to_versioned_migrations_without_data_loss() {
    let dir = common::temp_dir("migrations-sqlite");
    let path = dir.join("data.db");
    let workspace = Workspace::seed("migration-tests");
    {
        let store = SqliteStore::open(&path).expect("open");
        store.persist(&workspace).expect("persist");
        assert_eq!(schema_version(&path), 6);
    }
    // Simulate a legacy pre-migration database: tables exist, ledger absent.
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch("DROP TABLE schema_migrations;")
            .unwrap();
    }
    {
        let store = SqliteStore::open(&path).expect("reopen legacy db");
        assert_eq!(store.load().expect("load").expect("workspace"), workspace);
        assert_eq!(schema_version(&path), 6);
    }
    // A baseline database gains the outbox without changing its workspace.
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "DROP TABLE cluster_crdt_documents; DROP TABLE cluster_mutations; DROP TABLE cluster_publications; DROP TABLE api_tokens; DROP TABLE desktop_catalog; DROP TABLE desktop_workspace_snapshots; DELETE FROM schema_migrations WHERE version >= 2;",
            )
            .unwrap();
        assert_eq!(schema_version(&path), 1);
    }
    {
        let store = SqliteStore::open(&path).expect("migrate baseline database");
        assert_eq!(store.load().expect("load").expect("workspace"), workspace);
        assert_eq!(schema_version(&path), 6);
    }
    // Reopening an already migrated database is a no-op.
    {
        let store = SqliteStore::open(&path).expect("reopen migrated");
        assert_eq!(store.load().expect("load").expect("workspace"), workspace);
        assert_eq!(schema_version(&path), 6);
    }
    // A database from a newer binary fails closed and remains unchanged.
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute(
                "INSERT INTO schema_migrations (version, description, applied_at)
                 VALUES (99, 'future', 'future')",
                [],
            )
            .unwrap();
    }
    let error = SqliteStore::open(&path).expect_err("newer schema must be refused");
    assert!(error.to_string().contains("newer"), "{error}");
    assert_eq!(schema_version(&path), 99);
    let _ = std::fs::remove_dir_all(dir);
}
