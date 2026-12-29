//! PostgreSQL multi-node backup/restore script tests (spec 612).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn script(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scripts")
        .join("bash")
        .join(name)
}

#[test]
fn postgres_backup_scripts_and_docs_ship_the_contract() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let backup = fs::read_to_string(root.join("scripts/bash/backup-postgres.sh")).unwrap();
    for required in [
        "ION_OF_NOTES_POSTGRES_URL",
        "pg_dump",
        "--format",
        "pg_restore",
        "--list",
        "content.tar.gz",
        "COMMITTED",
        "sha256sum",
        "flock",
        "umask 077",
    ] {
        assert!(
            backup.contains(required),
            "backup script missing {required}"
        );
    }
    let restore = fs::read_to_string(root.join("scripts/bash/restore-postgres.sh")).unwrap();
    for required in [
        "COMMITTED",
        "manifest.json",
        "--single-transaction",
        "--no-owner",
        "content.tar.gz",
        "sha256sum",
    ] {
        assert!(
            restore.contains(required),
            "restore script missing {required}"
        );
    }
    let docs = fs::read_to_string(root.join("docs/operations/multi-node.md")).unwrap();
    for required in [
        "backup-postgres.sh",
        "restore-postgres.sh",
        "pgBackRest",
        "WAL-G",
        "cluster_content_objects",
        "ION_OF_NOTES_SHARED_CONTENT_DIR",
        "COMMITTED",
        "restic",
    ] {
        assert!(
            docs.contains(required),
            "multi-node docs missing {required}"
        );
    }
    let readme = fs::read_to_string(root.join("scripts/README.md")).unwrap();
    assert!(readme.contains("backup-postgres.sh"));
    assert!(readme.contains("restore-postgres.sh"));
}

#[cfg(unix)]
fn make_script(directory: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = directory.join(name);
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
fn fake_pg_dump() -> &'static str {
    r#"#!/bin/sh
set -eu
out=""
prev=""
for arg in "$@"; do
  if [ "$prev" = "--file" ] || [ "$prev" = "-f" ]; then out="$arg"; fi
  prev="$arg"
done
printf '%s\n' "$@" >> "$FAKE_PG_LOG"
if [ -n "${FAKE_PG_DUMP_FAIL:-}" ]; then exit "$FAKE_PG_DUMP_FAIL"; fi
if [ -z "$out" ]; then exit 90; fi
printf 'PGDMP-FAKE-DATABASE-CONTENT' > "$out"
"#
}

#[cfg(unix)]
fn fake_pg_restore() -> &'static str {
    r#"#!/bin/sh
set -eu
printf '%s\n' "$@" >> "$FAKE_PG_LOG"
if [ -n "${FAKE_PG_RESTORE_FAIL:-}" ]; then exit "$FAKE_PG_RESTORE_FAIL"; fi
"#
}

#[cfg(unix)]
#[test]
fn postgres_backup_and_restore_roundtrip_with_shared_content_and_verified_manifest() {
    use std::os::unix::fs::PermissionsExt;
    let root = common::temp_dir("pg-backup-roundtrip");
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    make_script(&bin, "pg_dump", fake_pg_dump());
    make_script(&bin, "pg_restore", fake_pg_restore());
    let content = root.join("shared-content");
    fs::create_dir_all(content.join("workspace-1")).unwrap();
    fs::write(content.join("workspace-1/upload-1"), b"SHARED-MEDIA-BYTES").unwrap();
    let backups = root.join("backups");
    let log = root.join("pg.log");
    let output = Command::new("bash")
        .arg(script("backup-postgres.sh"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env(
            "ION_OF_NOTES_POSTGRES_URL",
            "postgres://user:super-secret@db/ion",
        )
        .env("ION_OF_NOTES_POSTGRES_BACKUP_DIR", &backups)
        .env("ION_OF_NOTES_SHARED_CONTENT_DIR", &content)
        .env("ION_OF_NOTES_POSTGRES_JOB_LOCK_FILE", root.join("job.lock"))
        .env("ION_OF_NOTES_PG_DUMP_BIN", bin.join("pg_dump"))
        .env("ION_OF_NOTES_PG_RESTORE_BIN", bin.join("pg_restore"))
        .env("FAKE_PG_LOG", &log)
        .output()
        .expect("run postgres backup");
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("super-secret"));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("super-secret"));
    let bundle = fs::read_dir(&backups)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.is_dir())
        .expect("published postgres bundle");
    assert!(bundle.join("COMMITTED").is_file());
    assert_eq!(fs::read(bundle.join("COMMITTED")).unwrap(), b"COMMITTED\n");
    assert_eq!(
        fs::metadata(&bundle).unwrap().permissions().mode() & 0o077,
        0
    );
    assert_eq!(
        fs::read(bundle.join("database.dump")).unwrap(),
        b"PGDMP-FAKE-DATABASE-CONTENT"
    );
    let manifest = fs::read_to_string(bundle.join("manifest.json")).unwrap();
    assert!(manifest.contains(r#""format_version":1"#));
    assert!(manifest.contains(r#""shared_content_included":true"#));
    assert!(manifest.contains(r#""content":"content.tar.gz""#));
    assert!(!manifest.contains("super-secret"));
    assert!(!manifest.contains("SHARED-MEDIA-BYTES"));
    let pg_log = fs::read_to_string(&log).unwrap();
    assert!(pg_log.contains("--list"), "{pg_log}");
    assert!(pg_log.contains("--format"), "{pg_log}");
    assert!(!pg_log.contains("super-secret"));
    let staging_leftovers = fs::read_dir(&backups)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with('.'))
        .count();
    assert_eq!(staging_leftovers, 0);

    let restored_content = root.join("restored-content");
    let restore_log = root.join("restore.log");
    let interrupted = Command::new("bash")
        .arg(script("restore-postgres.sh"))
        .arg(&bundle)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env(
            "ION_OF_NOTES_POSTGRES_URL",
            "postgres://user:super-secret@db/ion",
        )
        .env("ION_OF_NOTES_SHARED_CONTENT_DIR", &restored_content)
        .env("ION_OF_NOTES_PG_RESTORE_BIN", bin.join("pg_restore"))
        .env("FAKE_PG_LOG", &restore_log)
        .env("FAKE_PG_RESTORE_FAIL", "71")
        .output()
        .unwrap();
    assert_eq!(interrupted.status.code(), Some(71));
    let marker = root.join("restored-content.restore-pending");
    assert!(marker.exists());
    assert!(restored_content.join("workspace-1/upload-1").exists());
    let output = Command::new("bash")
        .arg(script("restore-postgres.sh"))
        .arg(&bundle)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env(
            "ION_OF_NOTES_POSTGRES_URL",
            "postgres://user:super-secret@db/ion",
        )
        .env("ION_OF_NOTES_SHARED_CONTENT_DIR", &restored_content)
        .env("ION_OF_NOTES_PG_RESTORE_BIN", bin.join("pg_restore"))
        .env("FAKE_PG_LOG", &restore_log)
        .output()
        .expect("run postgres restore");
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read(restored_content.join("workspace-1/upload-1")).unwrap(),
        b"SHARED-MEDIA-BYTES"
    );
    assert!(!marker.exists());
    let restore_log = fs::read_to_string(&restore_log).unwrap();
    for required in [
        "--exit-on-error",
        "--single-transaction",
        "--no-owner",
        "--no-privileges",
        "--dbname",
        "database.dump",
    ] {
        assert!(restore_log.contains(required), "{restore_log}");
    }
    assert!(!restore_log.contains("super-secret"));
    // A second restore into the now non-empty content directory is refused.
    let rejected = Command::new("bash")
        .arg(script("restore-postgres.sh"))
        .arg(&bundle)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env(
            "ION_OF_NOTES_POSTGRES_URL",
            "postgres://user:super-secret@db/ion",
        )
        .env("ION_OF_NOTES_SHARED_CONTENT_DIR", &restored_content)
        .env("ION_OF_NOTES_PG_RESTORE_BIN", bin.join("pg_restore"))
        .env("FAKE_PG_LOG", &restore_log)
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    let _ = fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn postgres_backup_failure_cleans_staging_and_restore_rejects_tampering() {
    let root = common::temp_dir("pg-backup-failure");
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    make_script(&bin, "pg_dump", fake_pg_dump());
    make_script(&bin, "pg_restore", fake_pg_restore());
    let backups = root.join("backups");
    let missing_url = Command::new("bash")
        .arg(script("backup-postgres.sh"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("ION_OF_NOTES_POSTGRES_URL", "")
        .env("ION_OF_NOTES_POSTGRES_BACKUP_DIR", &backups)
        .env("ION_OF_NOTES_POSTGRES_JOB_LOCK_FILE", root.join("job.lock"))
        .env("ION_OF_NOTES_PG_DUMP_BIN", bin.join("pg_dump"))
        .env("ION_OF_NOTES_PG_RESTORE_BIN", bin.join("pg_restore"))
        .env("FAKE_PG_LOG", root.join("missing.log"))
        .output()
        .unwrap();
    assert!(!missing_url.status.success());
    assert!(!backups.exists() || fs::read_dir(&backups).unwrap().next().is_none());

    let log = root.join("failure.log");
    let failed = Command::new("bash")
        .arg(script("backup-postgres.sh"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("ION_OF_NOTES_POSTGRES_URL", "postgres://db/ion")
        .env("ION_OF_NOTES_POSTGRES_BACKUP_DIR", &backups)
        .env("ION_OF_NOTES_POSTGRES_JOB_LOCK_FILE", root.join("job.lock"))
        .env("ION_OF_NOTES_PG_DUMP_BIN", bin.join("pg_dump"))
        .env("ION_OF_NOTES_PG_RESTORE_BIN", bin.join("pg_restore"))
        .env("FAKE_PG_LOG", &log)
        .env("FAKE_PG_DUMP_FAIL", "7")
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert_eq!(
        fs::read_dir(&backups).unwrap().count(),
        0,
        "failed backup must not publish or leave staging"
    );

    // Build one valid bundle without shared content, then tamper the dump.
    let content = root.join("content");
    fs::create_dir_all(&content).unwrap();
    fs::write(content.join("file"), b"content").unwrap();
    let valid = Command::new("bash")
        .arg(script("backup-postgres.sh"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("ION_OF_NOTES_POSTGRES_URL", "postgres://db/ion")
        .env("ION_OF_NOTES_POSTGRES_BACKUP_DIR", &backups)
        .env("ION_OF_NOTES_POSTGRES_JOB_LOCK_FILE", root.join("job.lock"))
        .env("ION_OF_NOTES_PG_DUMP_BIN", bin.join("pg_dump"))
        .env("ION_OF_NOTES_PG_RESTORE_BIN", bin.join("pg_restore"))
        .env("FAKE_PG_LOG", &log)
        .output()
        .unwrap();
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    let bundle = fs::read_dir(&backups)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.is_dir())
        .unwrap();
    let manifest = fs::read_to_string(bundle.join("manifest.json")).unwrap();
    assert!(manifest.contains(r#""shared_content_included":false"#));
    fs::write(bundle.join("database.dump"), b"TAMPERED").unwrap();
    let restore_log = root.join("restore-rejected.log");
    let tampered = Command::new("bash")
        .arg(script("restore-postgres.sh"))
        .arg(&bundle)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("ION_OF_NOTES_POSTGRES_URL", "postgres://db/ion")
        .env(
            "ION_OF_NOTES_SHARED_CONTENT_DIR",
            root.join("restore-content"),
        )
        .env("ION_OF_NOTES_PG_RESTORE_BIN", bin.join("pg_restore"))
        .env("FAKE_PG_LOG", &restore_log)
        .output()
        .unwrap();
    assert!(!tampered.status.success());
    assert!(
        !restore_log.exists(),
        "hash mismatch must fail before pg_restore"
    );
    let _ = fs::remove_dir_all(root);
}
