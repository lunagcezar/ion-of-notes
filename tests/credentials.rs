mod common;

use ion_of_notes::credential_store::{
    CredentialStore, FileCredentialStore, MemoryCredentialStore, SystemCredentialStore,
};
use ion_of_notes::remote::{
    CredentialMigration, RemoteSession, clear_session_with_store, load_remembered_session,
    load_session_with_store, load_session_with_store_checked, read_session_at, save_session_at,
    save_session_with_store,
};
use std::io;

fn legacy_session() -> RemoteSession {
    RemoteSession {
        base_url: "https://migration.example.com/".into(),
        email: "Owner@workspace.local".into(),
        token: "legacy-test-token".into(),
    }
}

const MIGRATION_KEY: &str = "https://migration.example.com|owner@workspace.local";

struct UnavailableStore;

impl CredentialStore for UnavailableStore {
    fn set(&self, _key: &str, _secret: &str) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "credential provider unavailable",
        ))
    }

    fn get(&self, _key: &str) -> io::Result<Option<String>> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "credential provider unavailable",
        ))
    }

    fn delete(&self, _key: &str) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "credential provider unavailable",
        ))
    }
}

#[test]
fn checked_session_load_does_not_migrate_a_legacy_token() {
    let path = common::temp_path("checked-credential-load", "json");
    let store = MemoryCredentialStore::default();
    let session = legacy_session();
    save_session_at(&path, &session).unwrap();
    let original = std::fs::read(&path).unwrap();

    let loaded =
        load_session_with_store_checked(&path, "https://migration.example.com", &store).unwrap();
    assert_eq!(loaded, Some(session));
    assert!(store.get(MIGRATION_KEY).unwrap().is_none());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    common::remove(&path);
}

#[test]
fn clearing_a_session_attempts_file_removal_when_the_provider_fails() {
    let path = common::temp_path("credential-clear-failure", "json");
    let session = legacy_session();
    save_session_at(&path, &session).unwrap();

    let error = clear_session_with_store(&path, &session, &UnavailableStore).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(
        !path.exists(),
        "the plaintext fallback session still exists"
    );
}

#[test]
fn migration_reports_provider_unavailability_and_can_retry() {
    let directory = common::temp_dir("credential-migration-retry");
    let path = directory.join("remote-session.json");
    let session = legacy_session();
    save_session_at(&path, &session).unwrap();
    let original = std::fs::read(&path).unwrap();
    let pending = load_remembered_session(&path, None, &UnavailableStore)
        .unwrap()
        .unwrap();
    assert_eq!(pending.session, session);
    assert!(matches!(
        pending.migration,
        CredentialMigration::ProviderUnavailable(_)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), original);

    let available = MemoryCredentialStore::default();
    let migrated = load_remembered_session(&path, None, &available)
        .unwrap()
        .unwrap();
    assert_eq!(migrated.session, session);
    assert!(matches!(migrated.migration, CredentialMigration::Completed));
    assert!(
        read_session_at(&path, &session.base_url)
            .unwrap()
            .unwrap()
            .token
            .is_empty()
    );
    assert!(load_session_with_store_checked(&path, &session.base_url, &UnavailableStore).is_err());
    assert!(matches!(
        load_remembered_session(&path, None, &available)
            .unwrap()
            .unwrap()
            .migration,
        CredentialMigration::Unnecessary
    ));
    std::fs::remove_dir_all(directory).unwrap();
}

#[cfg(windows)]
#[test]
fn migration_preserves_the_previous_file_when_replacement_fails() {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_SHARE_READ: u32 = 1;

    let directory = common::temp_dir("credential-migration-publication");
    let path = directory.join("remote-session.json");
    let session = legacy_session();
    let store = MemoryCredentialStore::default();
    save_session_at(&path, &session).unwrap();
    let original = std::fs::read(&path).unwrap();
    let existing = std::fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&path)
        .unwrap();

    let pending = load_remembered_session(&path, None, &store)
        .unwrap()
        .unwrap();
    assert_eq!(pending.session, session);
    assert!(matches!(
        pending.migration,
        CredentialMigration::MetadataReplacementFailed(_)
    ));
    assert_eq!(
        store.get(MIGRATION_KEY).unwrap().as_deref(),
        Some(session.token.as_str())
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
    drop(existing);

    let migrated = load_remembered_session(&path, None, &store)
        .unwrap()
        .unwrap();
    assert!(matches!(migrated.migration, CredentialMigration::Completed));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn credential_store_keeps_tokens_out_of_metadata_file_and_supports_migration() {
    let dir = common::temp_dir("credential-store");
    let path = dir.join("remote-session.json");
    let store = MemoryCredentialStore::default();
    let session = RemoteSession {
        base_url: "https://notes.example.com".into(),
        email: "owner@workspace.local".into(),
        token: "sess_secret_token".into(),
    };
    save_session_with_store(&path, &session, &store).expect("save secure session");
    assert_eq!(
        store
            .get("https://notes.example.com|owner@workspace.local")
            .unwrap()
            .as_deref(),
        Some("sess_secret_token")
    );
    let metadata = read_session_at(&path, "https://notes.example.com")
        .unwrap()
        .unwrap();
    assert!(metadata.token.is_empty(), "token stays out of the file");
    let loaded = load_session_with_store(&path, "https://notes.example.com", &store).unwrap();
    assert_eq!(loaded.token, "sess_secret_token");
    assert!(load_session_with_store(&path, "https://other.example.com", &store).is_none());

    // Legacy file token migrates into the store and is removed from the file.
    let legacy_path = dir.join("legacy.json");
    let legacy = RemoteSession {
        base_url: "https://legacy.example.com".into(),
        email: "legacy@workspace.local".into(),
        token: "sess_legacy".into(),
    };
    save_session_at(&legacy_path, &legacy).expect("legacy save");
    let migrated =
        load_session_with_store(&legacy_path, "https://legacy.example.com", &store).unwrap();
    assert_eq!(migrated.token, "sess_legacy");
    assert!(
        read_session_at(&legacy_path, "https://legacy.example.com")
            .unwrap()
            .unwrap()
            .token
            .is_empty()
    );
    assert_eq!(
        store
            .get("https://legacy.example.com|legacy@workspace.local")
            .unwrap()
            .as_deref(),
        Some("sess_legacy")
    );

    clear_session_with_store(&path, &session, &store).expect("clear");
    assert!(
        store
            .get("https://notes.example.com|owner@workspace.local")
            .unwrap()
            .is_none()
    );
    assert!(
        read_session_at(&path, "https://notes.example.com")
            .unwrap()
            .is_none()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn file_credential_store_fallback_roundtrips_and_deletes() {
    let dir = common::temp_dir("file-credential-store");
    let path = dir.join("credentials.json");
    let store = FileCredentialStore::new(path.clone());
    store.set("server|user", "secret-token").unwrap();
    assert_eq!(
        store.get("server|user").unwrap().as_deref(),
        Some("secret-token")
    );
    store.delete("server|user").unwrap();
    assert!(store.get("server|user").unwrap().is_none());
    assert!(!path.exists(), "empty fallback file is removed");
    // Deleting a missing key/path stays idempotent.
    store.delete("server|user").unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn system_credential_store_uses_native_store_or_private_fallback() {
    let dir = common::temp_dir("system-credential-store");
    let fallback = dir.join("credentials.json");
    let store = SystemCredentialStore::with_fallback(fallback.clone());
    let key = format!(
        "https://{}.invalid|owner@workspace.local",
        dir.file_name().unwrap().to_string_lossy()
    );
    store.set(&key, "session-secret").unwrap();
    if std::env::var_os("ION_OF_NOTES_DISABLE_CREDENTIAL_STORE").as_deref()
        == Some(std::ffi::OsStr::new("1"))
    {
        assert!(
            fallback.is_file(),
            "explicit opt-out must use the private file"
        );
    } else if cfg!(windows) {
        assert!(
            !fallback.exists(),
            "Windows Credential Manager should hold the token"
        );
    }
    assert_eq!(store.get(&key).unwrap().as_deref(), Some("session-secret"));
    store.delete(&key).unwrap();
    assert!(store.get(&key).unwrap().is_none());
    let _ = std::fs::remove_dir_all(dir);
}
