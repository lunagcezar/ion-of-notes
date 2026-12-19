mod common;

use ion_of_notes::auth::{Account, AuthStore, Session, hash_password, hash_token};
use ion_of_notes::model::{Workspace, now_iso};
use ion_of_notes::ops::{backup_sqlite, preflight_config, restore_sqlite};
use ion_of_notes::store::{SqliteStore, WorkspaceStore};
use std::collections::BTreeMap;

#[test]
fn preflight_validates_secrets_urls_and_email_without_leaking_values() {
    let valid = BTreeMap::from([
        (
            "ION_OF_NOTES_OWNER_PASSWORD".to_string(),
            "owner-secret".to_string(),
        ),
        (
            "ION_OF_NOTES_PUBLIC_URL".to_string(),
            "https://notes.example.com".to_string(),
        ),
        (
            "ION_OF_NOTES_EMAIL_PROVIDER".to_string(),
            "resend".to_string(),
        ),
        ("RESEND_API_KEY".to_string(), "re_secret_key".to_string()),
        (
            "ION_OF_NOTES_EMAIL_FROM".to_string(),
            "notes@example.com".to_string(),
        ),
    ]);
    assert!(preflight_config(&valid).is_ok());

    let missing = BTreeMap::from([(
        "ION_OF_NOTES_PUBLIC_URL".to_string(),
        "https://notes.example.com".to_string(),
    )]);
    let errors = preflight_config(&missing).unwrap_err();
    assert!(errors.iter().any(|error| error.contains("OWNER_PASSWORD")));

    let insecure = BTreeMap::from([
        (
            "ION_OF_NOTES_OWNER_PASSWORD".to_string(),
            "secret".to_string(),
        ),
        (
            "ION_OF_NOTES_PUBLIC_URL".to_string(),
            "http://notes.example.com".to_string(),
        ),
    ]);
    let errors = preflight_config(&insecure).unwrap_err();
    assert!(errors.iter().any(|error| error.contains("https://")));

    let dev = BTreeMap::from([
        (
            "ION_OF_NOTES_OWNER_PASSWORD".to_string(),
            "secret".to_string(),
        ),
        (
            "ION_OF_NOTES_PUBLIC_URL".to_string(),
            "https://notes.example.com".to_string(),
        ),
        (
            "ION_OF_NOTES_ALLOW_DEFAULT_PASSWORD".to_string(),
            "1".to_string(),
        ),
    ]);
    assert!(preflight_config(&dev).is_err());

    let bad_email = BTreeMap::from([
        (
            "ION_OF_NOTES_OWNER_PASSWORD".to_string(),
            "secret".to_string(),
        ),
        (
            "ION_OF_NOTES_PUBLIC_URL".to_string(),
            "https://notes.example.com".to_string(),
        ),
        (
            "ION_OF_NOTES_EMAIL_PROVIDER".to_string(),
            "carrier-pigeon".to_string(),
        ),
    ]);
    let errors = preflight_config(&bad_email).unwrap_err();
    assert!(errors.iter().any(|error| error.contains("email")));
    assert!(
        !errors.join(" ").contains("secret"),
        "secrets are never printed"
    );
}

#[test]
fn sqlite_backup_restore_preserves_workspace_accounts_and_history() {
    let dir = common::temp_dir("backup-restore");
    let source = dir.join("data.db");
    let backup = dir.join("backup.db");
    let restored = dir.join("restored").join("data.db");
    let workspace = Workspace::seed("backup-tests");
    let connection;
    {
        let store = SqliteStore::open(&source).expect("open");
        store.persist(&workspace).expect("persist workspace");
        store
            .upsert_account(&Account {
                id: "account-owner".into(),
                member_id: "m-owner".into(),
                email: "owner@workspace.local".into(),
                password_hash: hash_password("secret").unwrap(),
                created_at: now_iso(),
            })
            .expect("account");
        let session = Session {
            token_hash: hash_token("sess_backup"),
            member_id: "m-owner".into(),
            created_at: now_iso(),
            expires_at: ion_of_notes::auth::session_expiry(),
        };
        store.save_session(&session).expect("session");
        connection = session;
    }
    backup_sqlite(&source, &backup).expect("backup");
    backup_sqlite(&source, &backup).expect_err("existing backup is not overwritten");
    restore_sqlite(&backup, &restored).expect("restore to fresh path");
    assert!(
        restore_sqlite(&backup, &restored).is_err(),
        "no overwrite on restore"
    );

    let store = SqliteStore::open(&restored).expect("open restored");
    assert_eq!(store.load().unwrap().unwrap(), workspace);
    assert!(
        store
            .find_account("owner@workspace.local")
            .unwrap()
            .is_some()
    );
    assert_eq!(
        store.find_session(&connection.token_hash).unwrap().unwrap(),
        connection
    );
    store
        .upsert_account(&Account {
            id: "account-after".into(),
            member_id: "m-owner".into(),
            email: "after@workspace.local".into(),
            password_hash: hash_password("after-secret").unwrap(),
            created_at: now_iso(),
        })
        .expect("persist after restore");

    let corrupt = dir.join("corrupt.db");
    std::fs::write(&corrupt, b"not a database").unwrap();
    let target = dir.join("never.db");
    assert!(restore_sqlite(&corrupt, &target).is_err());
    assert!(!target.exists(), "failed restore leaves no target");
    let _ = std::fs::remove_dir_all(dir);
}
