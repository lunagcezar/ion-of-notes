mod common;

use ion_of_notes::auth::{Account, AuthStore, Session, hash_password, hash_token};
use ion_of_notes::model::{Workspace, now_iso};
use ion_of_notes::ops::{
    OperationKind, OpsErrorKind, OpsPhase, backup_sqlite, backup_workspace, preflight_config,
    restore_sqlite, restore_workspace,
};
use ion_of_notes::store::{SqliteStore, WorkspaceStore};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output};

fn server_command(verb: &str, paths: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ion-of-notes-server"))
        .arg(verb)
        .args(paths)
        .output()
        .expect("run server operations CLI")
}

fn require_success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn assert_private_bundle(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o700,
            "{} must be a private directory",
            path.display()
        );
    }
    #[cfg(windows)]
    common::assert_owner_private_acl(path);
}

fn assert_private_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600,
            "{} must be a private file",
            path.display()
        );
    }
    #[cfg(windows)]
    common::assert_owner_private_acl(path);
}

#[test]
fn sqlite_restore_rejects_invalid_application_databases() {
    let root = common::temp_dir("restore-application-validity");
    let missing = root.join("missing.db");
    let target = root.join("target.db");
    assert_eq!(
        restore_sqlite(&missing, &target).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(!missing.exists());
    assert!(!target.exists());

    for (name, mutation, expected) in [
        ("empty", "", "schema"),
        ("other", "CREATE TABLE unrelated (id INTEGER)", "schema"),
        (
            "newer",
            "UPDATE schema_migrations SET version = 1000 WHERE version = (SELECT MAX(version) FROM schema_migrations)",
            "unsupported",
        ),
        (
            "missing-workspace",
            "DELETE FROM workspace_meta",
            "workspace",
        ),
        (
            "orphan-page",
            "UPDATE workspace_pages SET json = json_set(json, '$.parent', 'absent') WHERE id = 'p-home'",
            "page hierarchy",
        ),
        (
            "cyclic-page",
            "UPDATE workspace_pages SET json = json_set(json, '$.parent', id) WHERE id = 'p-home'",
            "page hierarchy",
        ),
        (
            "orphan-block",
            "UPDATE workspace_blocks SET parent_id = 'absent'",
            "block hierarchy",
        ),
        ("missing-auth", "DROP TABLE accounts", "accounts"),
        (
            "missing-cluster-outbox",
            "DROP TABLE cluster_publications",
            "cluster_publications",
        ),
    ] {
        let source = root.join(format!("{name}.db"));
        if !matches!(name, "empty" | "other") {
            let store = SqliteStore::open(&source).unwrap();
            store
                .persist_workspace(&Workspace::seed("restore validity"))
                .unwrap();
        }
        {
            let connection = rusqlite::Connection::open(&source).unwrap();
            connection.execute_batch(mutation).unwrap();
        }
        let original = std::fs::read(&source).unwrap();
        let error = restore_sqlite(&source, &target).unwrap_err().to_string();
        assert!(error.contains(expected), "{name}: {error}");
        assert!(!target.exists(), "{name}");
        assert_eq!(std::fs::read(&source).unwrap(), original, "{name}");
    }
    assert!(
        std::fs::read_dir(&root)
            .unwrap()
            .all(|entry| { entry.unwrap().file_type().unwrap().is_file() })
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn sqlite_restore_owns_its_staging_without_overwriting_other_paths() {
    let root = common::temp_dir("restore-exclusive-staging");
    let source = root.join("source.db");
    let target = root.join("target.db");
    let old_staging = target.with_extension("restore.tmp");
    {
        let store = SqliteStore::open(&source).unwrap();
        store
            .persist_workspace(&Workspace::seed("restore staging"))
            .unwrap();
    }
    std::fs::write(&old_staging, b"owned by another operation").unwrap();
    restore_sqlite(&source, &target).unwrap();
    assert_eq!(
        std::fs::read(&old_staging).unwrap(),
        b"owned by another operation"
    );
    let original = std::fs::read(&target).unwrap();
    assert_eq!(
        restore_sqlite(&source, &target).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(std::fs::read(&target).unwrap(), original);
    let unpublishable = root.join("x".repeat(300));
    assert!(restore_sqlite(&source, &unpublishable).is_err());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 3);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn sqlite_restore_requires_a_standalone_snapshot() {
    let root = common::temp_dir("restore-active-wal");
    let source = root.join("live.db");
    let target = root.join("restored.db");
    {
        let store = SqliteStore::open(&source).unwrap();
        store
            .persist_workspace(&Workspace::seed("uncheckpointed backup"))
            .unwrap();
        let error = restore_sqlite(&source, &target).unwrap_err().to_string();
        assert!(error.contains("standalone backup"), "{error}");
        assert!(!target.exists());
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn operation_errors_keep_operation_phase_and_classification() {
    use std::error::Error as _;

    let root = common::temp_dir("contextual-ops-errors");
    let missing = root.join("missing.db");
    let target = root.join("target.db");
    let error = restore_sqlite(&missing, &target).unwrap_err();
    assert_eq!(error.operation(), OperationKind::Restore);
    assert_eq!(error.phase(), OpsPhase::SourceCheck);
    assert_eq!(error.ops_kind(), OpsErrorKind::MissingSource);
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    assert!(error.source().is_some());

    let source = root.join("source.db");
    SqliteStore::open(&source)
        .unwrap()
        .persist_workspace(&Workspace::seed("contextual errors"))
        .unwrap();
    std::fs::write(&target, b"existing target").unwrap();
    let error = restore_sqlite(&source, &target).unwrap_err();
    assert_eq!(error.phase(), OpsPhase::DestinationCheck);
    assert_eq!(error.ops_kind(), OpsErrorKind::ExistingTarget);
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);

    let backup = root.join("existing-backup.db");
    std::fs::write(&backup, b"existing backup").unwrap();
    let error = backup_sqlite(&source, &backup).unwrap_err();
    assert_eq!(error.operation(), OperationKind::Backup);
    assert_eq!(error.phase(), OpsPhase::DestinationCheck);
    assert_eq!(error.ops_kind(), OpsErrorKind::ExistingTarget);

    let corrupt = root.join("corrupt.db");
    std::fs::write(&corrupt, b"not a database").unwrap();
    let corrupt_target = root.join("corrupt-target.db");
    let error = restore_sqlite(&corrupt, &corrupt_target).unwrap_err();
    assert_eq!(error.operation(), OperationKind::Restore);
    assert_eq!(error.phase(), OpsPhase::Verification);
    assert_eq!(error.ops_kind(), OpsErrorKind::InvalidDatabase);
    assert!(error.source().is_some());
    assert!(error.to_string().contains("verify database backup"));
    assert!(!corrupt_target.exists());

    let newer = root.join("newer.db");
    SqliteStore::open(&newer)
        .unwrap()
        .persist_workspace(&Workspace::seed("newer schema"))
        .unwrap();
    rusqlite::Connection::open(&newer)
        .unwrap()
        .execute("UPDATE schema_migrations SET version = 1000 WHERE version = (SELECT MAX(version) FROM schema_migrations)", [])
        .unwrap();
    let error = restore_sqlite(&newer, &root.join("newer-target.db")).unwrap_err();
    assert_eq!(error.phase(), OpsPhase::Verification);
    assert_eq!(error.ops_kind(), OpsErrorKind::UnsupportedSchema);

    let missing_bundle = root.join("missing-bundle");
    let bundle_target = root.join("bundle-target");
    let error = restore_workspace(&missing_bundle, &bundle_target).unwrap_err();
    assert_eq!(error.operation(), OperationKind::RestoreWorkspace);
    assert_eq!(error.phase(), OpsPhase::Manifest);
    assert_eq!(error.ops_kind(), OpsErrorKind::MissingContent);

    let future_bundle = root.join("future-bundle");
    std::fs::create_dir_all(&future_bundle).unwrap();
    std::fs::write(future_bundle.join("COMMITTED"), b"COMMITTED\n").unwrap();
    std::fs::write(
        future_bundle.join("manifest.json"),
        r#"{"format_version":99,"schema_version":1,"workspace_revision":1,"created_at":"x","database":{"bytes":0,"sha256":""},"uploads":{}}"#,
    )
    .unwrap();
    let error = restore_workspace(&future_bundle, &bundle_target).unwrap_err();
    assert_eq!(error.phase(), OpsPhase::Manifest);
    assert_eq!(error.ops_kind(), OpsErrorKind::UnsupportedFormat);
    assert!(!bundle_target.exists());
    assert!(!missing_bundle.exists());
    assert!(!std::fs::read(&source).unwrap().is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn workspace_bundle_recovers_media_accounts_and_history() {
    use ion_of_notes::app::build_server_sqlite_at_with_password;
    use ion_of_notes::auth::{LoginInput, SessionResponse};
    use ion_of_notes::server::{Method, RequestTransport, WorkspaceServer};

    fn login(server: &mut WorkspaceServer) -> String {
        let login = LoginInput {
            email: "owner@workspace.local".into(),
            password: "bundle test password".into(),
        };
        let response = server.handle(&common::v2_request(
            Method::Post,
            "/api/v2/auth/login",
            Some(serde_json::to_string(&login).unwrap()),
        ));
        assert_eq!(response.status, 200, "{}", response.body);
        common::data::<SessionResponse>(&response).token
    }

    let root = common::temp_dir("workspace-bundle");
    let source = root.join("source");
    let bundle = root.join("bundle");
    let restored = root.join("restored");
    let source_database = source.join("database.sqlite3");
    let source_uploads = source.join("uploads");
    let open = |directory: &Path, password| {
        let mut server = build_server_sqlite_at_with_password(
            directory.join("database.sqlite3"),
            directory.join("never-workspace.json"),
            directory.join("never-collab.json"),
            password,
        )
        .expect("open workspace");
        server.use_uploads_dir(directory.join("uploads"));
        server
    };
    let image = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1" fill="red"/></svg>"#;
    let video = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    let (image_asset, video_id, versions) = {
        let mut server = open(&source, Some("bundle test password"));
        let token = login(&mut server);
        let mut upload = |path, bytes: &[u8]| {
            let mut request = common::v2_request_as(&token, Method::Post, path, None);
            request.body_bytes = Some(bytes.to_vec());
            let response = server.handle(&request);
            assert_eq!(response.status, 201, "{}", response.body);
            common::data::<serde_json::Value>(&response)
        };
        let image_id = upload("/api/v2/media", image)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let video_id = upload("/api/v2/media/video?page_id=p-home", video)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let asset = server
            .workspace
            .assets
            .iter()
            .find(|asset| asset.id == image_id)
            .unwrap()
            .clone();
        let page = server.workspace.page("p-home").unwrap();
        server.collab.record_version(page, "owner");
        let mut page = page.clone();
        page.title = "Historical revision".into();
        server.collab.record_version(&page, "owner");
        SqliteStore::open(&source_database)
            .unwrap()
            .persist_collab(&server.collab)
            .unwrap();
        (asset, video_id, server.collab.versions.clone())
    };

    let source_blob = source_uploads.join(&video_id);
    std::fs::remove_file(&source_blob).unwrap();
    let missing = server_command(
        "--backup-workspace",
        &[&source_database, &source_uploads, &bundle],
    );
    assert!(!missing.status.success());
    assert!(!bundle.exists());
    assert!(
        std::fs::read_dir(&root).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".ion-workspace-")
        }),
        "failed backup leaves no owned staging directory"
    );
    std::fs::write(&source_blob, video).unwrap();
    require_success(server_command(
        "--backup-workspace",
        &[&source_database, &source_uploads, &bundle],
    ));
    assert_eq!(
        std::fs::read(bundle.join("COMMITTED")).unwrap(),
        b"COMMITTED\n"
    );
    assert!(bundle.join("manifest.json").is_file());
    assert!(bundle.join("database.sqlite3").is_file());
    assert_private_bundle(&bundle);
    assert_private_bundle(&bundle.join("uploads"));
    for file in [
        bundle.join("database.sqlite3"),
        bundle.join("manifest.json"),
        bundle.join("COMMITTED"),
        bundle.join("uploads").join(&video_id),
    ] {
        assert_private_file(&file);
    }

    // An incomplete publication (missing completion marker) is rejected
    // clearly and leaves the destination untouched.
    let marker = bundle.join("COMMITTED");
    let saved_marker = std::fs::read(&marker).unwrap();
    std::fs::remove_file(&marker).unwrap();
    let incomplete_target = root.join("incomplete-restore");
    let incomplete = restore_workspace(&bundle, &incomplete_target).unwrap_err();
    assert_eq!(incomplete.phase(), OpsPhase::Manifest);
    assert_eq!(incomplete.ops_kind(), OpsErrorKind::MissingContent);
    assert!(
        incomplete.to_string().contains("COMMITTED")
            || incomplete.to_string().contains("completion marker"),
        "{incomplete}"
    );
    assert!(!incomplete_target.exists());
    std::fs::write(&marker, b"PARTIAL\n").unwrap();
    let invalid = restore_workspace(&bundle, &incomplete_target).unwrap_err();
    assert!(
        invalid.to_string().contains("incomplete") || invalid.to_string().contains("COMMITTED"),
        "{invalid}"
    );
    assert!(!incomplete_target.exists());
    std::fs::write(&marker, saved_marker).unwrap();

    let database_only = root.join("database-only.db");
    let rejection = server_command(
        "--restore",
        &[&bundle.join("database.sqlite3"), &database_only],
    );
    assert!(!rejection.status.success());
    assert!(String::from_utf8_lossy(&rejection.stderr).contains("--restore-workspace"));
    assert!(!database_only.exists());
    std::fs::rename(&source, root.join("unavailable-source")).unwrap();

    let bundle_blob = bundle.join("uploads").join(&video_id);
    std::fs::remove_file(&bundle_blob).unwrap();
    assert!(
        !server_command("--restore-workspace", &[&bundle, &restored])
            .status
            .success()
    );
    std::fs::write(&bundle_blob, vec![0; video.len()]).unwrap();
    assert!(
        !server_command("--restore-workspace", &[&bundle, &restored])
            .status
            .success()
    );
    assert!(!restored.exists());
    std::fs::write(&bundle_blob, video).unwrap();

    require_success(server_command("--restore-workspace", &[&bundle, &restored]));
    assert_private_bundle(&restored);
    assert_private_bundle(&restored.join("uploads"));
    for file in [
        restored.join("database.sqlite3"),
        restored.join("uploads").join(&video_id),
    ] {
        assert_private_file(&file);
    }
    let interrupted = root.join("interrupted-destination");
    std::fs::create_dir(&interrupted).unwrap();
    std::fs::write(interrupted.join("partial.txt"), b"keep").unwrap();
    assert!(
        !server_command("--restore-workspace", &[&bundle, &interrupted])
            .status
            .success()
    );
    assert_eq!(
        std::fs::read(interrupted.join("partial.txt")).unwrap(),
        b"keep",
        "an interrupted destination is never overwritten or silently cleaned"
    );
    assert!(
        !server_command("--restore-workspace", &[&bundle, &restored])
            .status
            .success()
    );
    for _ in 0..2 {
        let mut server = open(&restored, None);
        login(&mut server);
        assert_eq!(server.workspace.assets, vec![image_asset.clone()]);
        assert_eq!(server.read_video_blob(&video_id).unwrap(), video);
        assert_eq!(server.collab.versions, versions);
    }
    std::fs::remove_dir_all(root).unwrap();
}

fn backup_lock_path(root: &Path) -> std::path::PathBuf {
    root.join(".ion-backup.lock")
}

fn seeded_upload_workspace(database: &Path, uploads: &Path, upload_id: &str, body: &[u8]) {
    use ion_of_notes::model::{FileUpload, UploadStatus};
    let mut workspace = Workspace::seed("backup lock test");
    workspace.file_uploads.push(FileUpload {
        object: "file_upload".into(),
        id: upload_id.into(),
        created_time: now_iso(),
        last_edited_time: now_iso(),
        expiry_time: None,
        status: UploadStatus::Uploaded,
        completed: true,
        filename: Some("fixture.bin".into()),
        content_type: Some("application/octet-stream".into()),
        content_length: Some(body.len() as u64),
        upload_url: None,
        complete_url: None,
        created_by: None,
        page_id: None,
    });
    SqliteStore::open(database)
        .unwrap()
        .persist_workspace(&workspace)
        .unwrap();
    std::fs::create_dir_all(uploads).unwrap();
    std::fs::write(uploads.join(upload_id), body).unwrap();
}

#[test]
fn backup_waits_for_an_exclusive_upload_storage_lock() {
    use std::fs::OpenOptions;
    use std::sync::mpsc;
    use std::time::Duration;

    let root = common::temp_dir("backup-shared-lock");
    let database = root.join("source.sqlite3");
    let uploads = root.join("uploads");
    let destination = root.join("bundle");
    seeded_upload_workspace(&database, &uploads, "upload-lock", b"locked bytes");
    let path = backup_lock_path(&root);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    lock.lock().unwrap();

    let (started, wait_started) = mpsc::channel();
    let (done, wait_done) = mpsc::channel();
    let database_thread = database.clone();
    let uploads_thread = uploads.clone();
    let destination_thread = destination.clone();
    let worker = std::thread::spawn(move || {
        started.send(()).unwrap();
        let result = backup_workspace(&database_thread, &uploads_thread, &destination_thread);
        done.send(result).unwrap();
    });
    wait_started.recv().unwrap();
    assert!(
        wait_done.recv_timeout(Duration::from_millis(200)).is_err(),
        "backup must wait for the exclusive upload storage lock"
    );
    assert!(!destination.exists());
    lock.unlock().unwrap();
    drop(lock);
    wait_done
        .recv_timeout(Duration::from_secs(10))
        .expect("backup completes after unlock")
        .expect("backup succeeds");
    worker.join().unwrap();
    assert!(destination.join("COMMITTED").is_file());
    assert_eq!(
        std::fs::read(destination.join("uploads").join("upload-lock")).unwrap(),
        b"locked bytes"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn upload_pruning_waits_for_a_shared_backup_lock() {
    use ion_of_notes::model::{FileUpload, UploadStatus};
    use ion_of_notes::server::WorkspaceServer;
    use std::fs::OpenOptions;
    use std::sync::mpsc;
    use std::time::Duration;

    let root = common::temp_dir("backup-prune-lock");
    let uploads = root.join("uploads");
    std::fs::create_dir_all(&uploads).unwrap();
    std::fs::write(uploads.join("upload-expired"), b"expired").unwrap();
    let mut workspace = Workspace::seed("prune lock test");
    workspace.file_uploads.push(FileUpload {
        object: "file_upload".into(),
        id: "upload-expired".into(),
        created_time: "2000-01-01T00:00:00Z".into(),
        last_edited_time: "2000-01-01T00:00:00Z".into(),
        expiry_time: Some("2000-01-01T01:00:00Z".into()),
        status: UploadStatus::Pending,
        completed: false,
        filename: None,
        content_type: None,
        content_length: Some(7),
        upload_url: None,
        complete_url: None,
        created_by: None,
        page_id: None,
    });
    let mut server = WorkspaceServer::new(workspace);
    server.use_uploads_dir(uploads.clone());
    let path = backup_lock_path(&root);
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    lock.lock_shared().unwrap();

    let (done, wait_done) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let changed = server.prune_uploads();
        let remaining = server.workspace.file_uploads.len();
        done.send((changed, remaining)).unwrap();
    });
    assert!(
        wait_done.recv_timeout(Duration::from_millis(200)).is_err(),
        "pruning must wait for the shared backup lock"
    );
    assert!(
        uploads.join("upload-expired").exists(),
        "physical deletion cannot race a backup"
    );
    lock.unlock().unwrap();
    drop(lock);
    let (changed, remaining) = wait_done
        .recv_timeout(Duration::from_secs(10))
        .expect("pruning completes after unlock");
    worker.join().unwrap();
    assert!(changed);
    assert_eq!(remaining, 0);
    assert!(!uploads.join("upload-expired").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn bundle_publication_syncs_files_before_writing_the_completion_marker() {
    let source = include_str!("../src/ops/workspace_bundle.rs");
    let marker = source
        .find("write_completion_marker(&stage.path, operation)?")
        .expect("backup writes completion marker");
    let upload_sync = source
        .find("sync_directory(&staged_uploads)")
        .expect("staging syncs uploads directory");
    let manifest_sync = source
        .find("\"sync workspace bundle manifest\"")
        .expect("manifest sync");
    assert!(manifest_sync < marker && upload_sync < marker);
    assert!(source.contains("[DATABASE, UPLOADS, MANIFEST, COMPLETION_MARKER]"));
    assert!(source.contains("sync_directory(&target.path)?"));
    assert!(source.contains("validate_completion_marker(bundle, operation)?"));
}

#[test]
fn bundle_authenticity_is_documented_as_integrity_only() {
    let docs = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("docs/security/persistence-integrity.md"),
    )
    .unwrap();
    let lower = docs.to_lowercase();
    for required in [
        "committed",
        "completion marker",
        "integrity-only",
        "not authent",
        "signature",
        "mac",
    ] {
        assert!(
            lower.contains(required),
            "persistence integrity docs missing authenticity boundary term: {required}"
        );
    }
}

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

#[test]
fn backup_rejects_semantically_inconsistent_workspace_before_publication() {
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::store::SnapshotStore;

    let root = common::temp_dir("backup-semantic-integrity");
    let source = root.join("source");
    let uploads = source.join("uploads");
    std::fs::create_dir_all(&uploads).unwrap();
    let database = source.join("database.sqlite3");
    let bundle = root.join("rejected-bundle");
    let mut workspace = Workspace::seed("semantic backup");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    // p-tasks is an active child of p-projects.
    workspace.page_mut("p-projects").unwrap().trashed = true;
    workspace.sync_revision_digest();
    SqliteStore::open(&database)
        .unwrap()
        .persist_snapshots(&workspace, &CollabState::new())
        .unwrap();
    let error = backup_workspace(&database, &uploads, &bundle).unwrap_err();
    assert_eq!(error.ops_kind(), OpsErrorKind::IntegrityMismatch);
    assert_eq!(error.phase(), OpsPhase::Verification);
    assert!(
        error.to_string().contains("trashed parent"),
        "backup should report the structural inconsistency before publishing: {error}"
    );
    assert!(
        !bundle.exists(),
        "semantically inconsistent backup must not be published"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn restore_rejects_semantically_inconsistent_workspace_bundle() {
    use ion_of_notes::collab::CollabState;
    use ion_of_notes::store::SnapshotStore;
    use sha2::{Digest, Sha256};

    let root = common::temp_dir("restore-semantic-integrity");
    let source = root.join("source");
    let uploads = source.join("uploads");
    std::fs::create_dir_all(&uploads).unwrap();
    let database = source.join("database.sqlite3");
    let bundle = root.join("bundle");
    let destination = root.join("restored");
    let mut workspace = Workspace::seed("semantic restore");
    workspace.ensure_data_sources();
    workspace.ensure_views();
    workspace.sync_revision_digest();
    SqliteStore::open(&database)
        .unwrap()
        .persist_snapshots(&workspace, &CollabState::new())
        .unwrap();
    backup_workspace(&database, &uploads, &bundle).expect("valid workspace backs up");
    let bundled_database = bundle.join("database.sqlite3");
    let admin = rusqlite::Connection::open(&bundled_database).unwrap();
    admin
        .execute(
            "UPDATE workspace_meta SET json = json_set(json, '$.revision_digest', 'corrupted') WHERE id = 1",
            [],
        )
        .unwrap();
    drop(admin);
    let bytes = std::fs::read(&bundled_database).unwrap();
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let manifest_path = bundle.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    manifest["database"]["bytes"] = serde_json::json!(bytes.len() as u64);
    manifest["database"]["sha256"] = serde_json::json!(digest);
    std::fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let error = restore_workspace(&bundle, &destination).unwrap_err();
    assert_eq!(error.ops_kind(), OpsErrorKind::IntegrityMismatch);
    assert_eq!(error.phase(), OpsPhase::Verification);
    assert!(
        error.to_string().contains("revision digest"),
        "semantic restore error should explain digest mismatch: {error}"
    );
    assert!(!destination.exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn evidence_bundle_binds_validated_components_to_package_bytes() {
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    let root = common::temp_dir("evidence-binding");
    let package = root.join("package");
    std::fs::create_dir_all(&package).unwrap();
    let apk_bytes = b"fake android apk bytes";
    let server_bytes = b"fake android server bytes";
    std::fs::write(package.join("ion-of-notes.apk"), apk_bytes).unwrap();
    std::fs::write(package.join("ion-of-notes-server"), server_bytes).unwrap();
    let sha = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    let apk_sha = sha(apk_bytes);
    let server_sha = sha(server_bytes);
    let commit = "a".repeat(40);
    let manifest = serde_json::json!({
        "platform": "android",
        "target": "aarch64-linux-android",
        "profile": "debug",
        "version": "0.1.0",
        "generated_at": "2027-01-01T00:00:00+00:00",
        "source_commit": commit,
        "source_dirty": false,
        "toolchain": "rustc test",
        "features": "postgres,redis",
        "server_mode": "native",
        "abi": "arm64-v8a",
        "tested_artifact_sha256": apk_sha,
        "tested_artifact_path": "ion-of-notes.apk",
        "install": "adb install -r ion-of-notes.apk",
        "artifacts": [
            {"name": "ion-of-notes.apk", "path": "ion-of-notes.apk", "kind": "client", "size_bytes": apk_bytes.len(), "sha256": apk_sha},
            {"name": "ion-of-notes-server", "path": "ion-of-notes-server", "kind": "server", "size_bytes": server_bytes.len(), "sha256": server_sha},
        ],
    });
    let manifest_text = serde_json::to_string_pretty(&manifest).unwrap() + "\n";
    std::fs::write(package.join("manifest.json"), &manifest_text).unwrap();
    let sums = format!(
        "{}  ion-of-notes-server\n{}  ion-of-notes.apk\n{}  manifest.json\n",
        server_sha,
        apk_sha,
        sha(manifest_text.as_bytes()),
    );
    std::fs::write(package.join("SHA256SUMS"), sums).unwrap();
    let physical_log = root.join("logcat.txt");
    let physical_app_log = root.join("application-log.txt");
    std::fs::write(
        &physical_log,
        "01-01 system secret line   \n01-01 I IonOfNotes: app started   \n",
    )
    .unwrap();
    std::fs::write(
        &physical_app_log,
        "01-01 I IonOfNotes: app started   \n01-01 I OtherApp: should be filtered   \n",
    )
    .unwrap();
    let physical = root.join("physical.json");
    std::fs::write(
        &physical,
        serde_json::json!({
            "status": "physical-smoke-captured",
            "serial": "TEST-SERIAL",
            "device_model": "TEST-MODEL",
            "android_api": 37,
            "apk_sha256": apk_sha,
            "protocol_automated": true,
            "checks": {
                "clean_install": true,
                "first_frame_rendered": true,
                "process_alive": true,
                "logcat_clean": true,
                "background_resume": true,
                "rotation_survived": true,
                "force_stop_relaunch": true,
            },
            "evidence": {
                "devices": root.join("devices.txt").to_string_lossy(),
                "logcat": physical_log.to_string_lossy(),
                "application_log": physical_app_log.to_string_lossy(),
            },
        })
        .to_string(),
    )
    .unwrap();
    let operational = root.join("operational.json");
    let scenarios: serde_json::Map<String, serde_json::Value> = [
        "services",
        "startup-two-nodes",
        "cross-node-auth",
        "cross-node-pages",
        "redis-shared-rate-store",
        "cross-node-crdt",
        "cross-node-media",
        "android-offline-linux-serves",
        "android-restart-recovery",
        "linux-offline-android-serves",
        "linux-restart-recovery",
        "client-endpoint-failover",
        "redis-shared-quota",
    ]
    .into_iter()
    .map(|name| (name.to_string(), serde_json::json!("passed")))
    .collect();
    std::fs::write(
        &operational,
        serde_json::json!({
            "status": "passed",
            "host_os": "linux",
            "device_serial": "TEST-SERIAL",
            "android_binary_sha256": server_sha,
            "linux_binary_sha256": sha(b"external linux node"),
            "scenarios": scenarios,
            "logs": {"linux_runs": [], "android_runs": []},
        })
        .to_string(),
    )
    .unwrap();
    let evidence_root = root.join("evidence");
    let output = Command::new("python3")
        .arg(root_path().join("scripts/evidence_bundle.py"))
        .args(["bind", "--package"])
        .arg(&package)
        .arg("--physical")
        .arg(&physical)
        .arg("--operational")
        .arg(&operational)
        .arg("--out")
        .arg(&evidence_root)
        .output()
        .expect("run evidence bind");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let bound = String::from_utf8_lossy(&output.stdout);
    assert!(bound.contains("android-client-apk physical"));
    assert!(bound.contains("android-server-node operational"));

    let artifact_root = evidence_root.join(&commit).join(&apk_sha);
    let runs: Vec<PathBuf> = std::fs::read_dir(&artifact_root)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.is_dir() && !path.file_name().unwrap().to_string_lossy().starts_with('.')
        })
        .collect();
    assert_eq!(runs.len(), 1, "bind publishes one run directory");
    let bundle = runs[0].clone();
    let output = Command::new("python3")
        .arg(root_path().join("scripts/package_manifest.py"))
        .args(["verify", "--out"])
        .arg(&package)
        .arg("--evidence")
        .arg(&bundle)
        .output()
        .expect("verify package with evidence");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let verified = String::from_utf8_lossy(&output.stdout);
    assert!(
        verified.contains("validated component: android-client-apk (physical)")
            && verified.contains("validated component: android-server-node (operational)"),
        "{verified}"
    );
    assert!(
        verified.contains("validated packaged components: android-client-apk, android-server-node")
    );
    let output = Command::new("python3")
        .arg(root_path().join("scripts/evidence_bundle.py"))
        .args(["bind", "--package"])
        .arg(&package)
        .arg("--physical")
        .arg(&physical)
        .arg("--operational")
        .arg(&operational)
        .arg("--out")
        .arg(&evidence_root)
        .args(["--run-id", "run-second"])
        .output()
        .expect("run second evidence bind");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        bundle.join("summary.json").is_file(),
        "previous run preserved"
    );
    assert!(
        artifact_root.join("run-second/summary.json").is_file(),
        "new run published alongside previous run"
    );
    let public_summary = std::fs::read_to_string(bundle.join("summary.json")).unwrap();
    assert!(!public_summary.contains("TEST-SERIAL"));
    assert!(!public_summary.contains(&root.to_string_lossy().to_string()));
    let public_runtime = std::fs::read_to_string(bundle.join("runtime.json")).unwrap();
    assert!(!public_runtime.contains("TEST-SERIAL"));
    let application_log =
        std::fs::read_to_string(bundle.join("logs/physical-application-log.txt")).unwrap();
    assert!(application_log.contains("IonOfNotes"));
    assert!(!application_log.contains("should be filtered"));
    assert!(!application_log.lines().any(|line| line.ends_with(' ')));

    let failed_summary = root.join("failed-physical.json");
    std::fs::write(
        &failed_summary,
        serde_json::json!({
            "status": "failed",
            "apk_sha256": apk_sha,
            "protocol_automated": true,
            "checks": {
                "clean_install": false,
                "first_frame_rendered": false,
            },
        })
        .to_string(),
    )
    .unwrap();
    let output = Command::new("python3")
        .arg(root_path().join("scripts/evidence_bundle.py"))
        .args(["bind", "--package"])
        .arg(&package)
        .arg("--physical")
        .arg(&failed_summary)
        .arg("--out")
        .arg(root.join("failed-evidence"))
        .output()
        .expect("run failed-status bind");
    assert!(
        !output.status.success(),
        "failed physical evidence must not bind"
    );
    let failed_stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        failed_stderr.contains("physical status is 'failed'")
            && failed_stderr.contains("physical required check clean_install"),
        "{failed_stderr}"
    );

    let mismatched = root.join("mismatched.json");
    std::fs::write(
        &mismatched,
        serde_json::json!({
            "status": "physical-smoke-captured",
            "apk_sha256": "b".repeat(64),
            "protocol_automated": true,
            "checks": {
                "clean_install": true,
                "first_frame_rendered": true,
                "process_alive": true,
                "logcat_clean": true,
                "background_resume": true,
                "rotation_survived": true,
                "force_stop_relaunch": true,
            },
        })
        .to_string(),
    )
    .unwrap();
    let output = Command::new("python3")
        .arg(root_path().join("scripts/evidence_bundle.py"))
        .args(["bind", "--package"])
        .arg(&package)
        .arg("--physical")
        .arg(&mismatched)
        .arg("--out")
        .arg(root.join("bad-evidence"))
        .output()
        .expect("run mismatched bind");
    assert!(
        !output.status.success(),
        "binding mismatched APK evidence must fail"
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("does not match package artifact"));
    let _ = std::fs::remove_dir_all(root);
}

fn root_path() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}
