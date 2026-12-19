mod common;

use ion_of_notes::credential_store::{CredentialStore, FileCredentialStore, MemoryCredentialStore};
use ion_of_notes::remote::{
    RemoteSession, clear_session_with_store, load_session_with_store, read_session_at,
    save_session_at, save_session_with_store,
};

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
    let store = FileCredentialStore::new(dir.join("credentials.json"));
    store.set("server|user", "secret-token").unwrap();
    assert_eq!(
        store.get("server|user").unwrap().as_deref(),
        Some("secret-token")
    );
    store.delete("server|user").unwrap();
    assert!(store.get("server|user").unwrap().is_none());
    let _ = std::fs::remove_dir_all(dir);
}
