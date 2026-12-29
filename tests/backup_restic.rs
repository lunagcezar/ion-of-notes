mod common;

use ion_of_notes::model::Workspace;
use ion_of_notes::store::SqliteStore;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/backup-restic.sh")
}

#[test]
fn backup_image_and_profile_document_external_restic_job() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = fs::read_to_string(root.join("scripts/backup-restic.sh")).unwrap();
    for required in [
        "--backup-workspace",
        "COMMITTED",
        "manifest.json",
        "restic backup",
        "--tag ion-of-notes",
        "--host",
        "RESTIC_PASSWORD_FILE",
        "RESTIC_REPOSITORY",
        "flock",
        "umask 077",
        "chmod 600",
    ] {
        assert!(
            script.contains(required),
            "restic script missing {required}"
        );
    }
    let dockerfile = fs::read_to_string(root.join("Dockerfile")).unwrap();
    assert!(dockerfile.contains("AS backup"));
    assert!(dockerfile.contains("restic") && dockerfile.contains("openssh-client"));
    assert!(dockerfile.contains("/usr/local/bin/backup-restic"));
    let compose = fs::read_to_string(root.join("compose.prod.yml")).unwrap();
    let restic = compose
        .split_once("  restic-backup:")
        .expect("restic backup profile missing")
        .1;
    for required in [
        "profiles: [\"restic\"]",
        "target: backup",
        "RESTIC_REPOSITORY",
        "RESTIC_PASSWORD_FILE",
        "ion-data:/data:ro",
        "ion-backup-lock:/data-lock",
        "backup-restic",
    ] {
        assert!(
            restic.contains(required),
            "restic profile missing {required}"
        );
    }
    let docs = fs::read_to_string(root.join("docs/deployment.md")).unwrap();
    for required in [
        "restic",
        "RESTIC_REPOSITORY",
        "RESTIC_PASSWORD_FILE",
        "sftp:",
        "known_hosts",
        "backup-restic.sh",
    ] {
        assert!(docs.to_lowercase().contains(&required.to_lowercase()));
    }
}

#[cfg(unix)]
fn make_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

#[cfg(unix)]
fn make_fake_restic(directory: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = directory.join("restic");
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
fn seed_source(root: &Path) -> (PathBuf, PathBuf) {
    let database = root.join("ion-of-notes.sqlite3");
    let uploads = root.join("uploads");
    fs::create_dir_all(&uploads).unwrap();
    SqliteStore::open(&database)
        .unwrap()
        .persist_workspace(&Workspace::seed("restic job test"))
        .unwrap();
    (database, uploads)
}

#[cfg(unix)]
fn fake_restic_body() -> &'static str {
    r#"#!/bin/sh
set -eu
printf '%s\n' "$@" >> "$FAKE_RESTIC_LOG"
if [ -n "${FAKE_RESTIC_FAIL:-}" ]; then
  exit "$FAKE_RESTIC_FAIL"
fi
if [ -n "${FAKE_RESTIC_SLEEP:-}" ]; then
  touch "$FAKE_RESTIC_ENTERED"
  sleep "$FAKE_RESTIC_SLEEP"
fi
last=""
for arg in "$@"; do last="$arg"; done
test -f "$last/COMMITTED"
test -f "$last/manifest.json"
test -f "$last/database.sqlite3"
printf '%s\n' "$last" > "$FAKE_RESTIC_BUNDLE_PATH"
"#
}

#[cfg(unix)]
#[test]
fn restic_job_stages_committed_bundle_calls_restic_and_cleans_up() {
    let root = common::temp_dir("restic-success");
    let (database, uploads) = seed_source(&root);
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    make_fake_restic(&bin, fake_restic_body());
    let log = root.join("restic.log");
    let captured = root.join("bundle-path.txt");
    let password = root.join("restic-password");
    fs::write(&password, b"super-secret-restic-password").unwrap();
    make_private(&password);
    let staging = root.join("staging");
    let output = Command::new("bash")
        .arg(script())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env(
            "ION_OF_NOTES_SERVER_BIN",
            env!("CARGO_BIN_EXE_ion-of-notes-server"),
        )
        .env("ION_OF_NOTES_DATABASE", &database)
        .env("ION_OF_NOTES_UPLOADS", &uploads)
        .env("ION_OF_NOTES_BACKUP_STAGING", &staging)
        .env("ION_OF_NOTES_BACKUP_LOCK_FILE", root.join("storage.lock"))
        .env("ION_OF_NOTES_BACKUP_JOB_LOCK_FILE", root.join("job.lock"))
        .env("ION_OF_NOTES_BACKUP_HOST", "restic-test-host")
        .env("RESTIC_REPOSITORY", "sftp:backup@example.invalid:/srv/ion")
        .env("RESTIC_PASSWORD_FILE", &password)
        .env("FAKE_RESTIC_LOG", &log)
        .env("FAKE_RESTIC_BUNDLE_PATH", &captured)
        .output()
        .expect("run backup-restic job");
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stdout.contains("super-secret-restic-password"));
    assert!(!stderr.contains("super-secret-restic-password"));
    let args = fs::read_to_string(&log).unwrap();
    for expected in [
        "backup",
        "--tag",
        "ion-of-notes",
        "--host",
        "restic-test-host",
    ] {
        assert!(
            args.contains(expected),
            "restic args missing {expected}: {args}"
        );
    }
    let bundle = fs::read_to_string(&captured).unwrap();
    assert!(bundle.contains("ion-backup."), "{bundle}");
    assert!(
        !Path::new(bundle.trim()).exists(),
        "staging bundle must be removed"
    );
    let remaining = fs::read_dir(&staging)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(
        remaining, 0,
        "staging directory must be empty after success"
    );
    let _ = fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn restic_job_failure_cleans_staging_and_preserves_exit_code() {
    let root = common::temp_dir("restic-failure");
    let (database, uploads) = seed_source(&root);
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    make_fake_restic(&bin, fake_restic_body());
    let password = root.join("restic-password");
    fs::write(&password, b"secret").unwrap();
    make_private(&password);
    let staging = root.join("staging");
    let output = Command::new("bash")
        .arg(script())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env(
            "ION_OF_NOTES_SERVER_BIN",
            env!("CARGO_BIN_EXE_ion-of-notes-server"),
        )
        .env("ION_OF_NOTES_DATABASE", &database)
        .env("ION_OF_NOTES_UPLOADS", &uploads)
        .env("ION_OF_NOTES_BACKUP_STAGING", &staging)
        .env("ION_OF_NOTES_BACKUP_LOCK_FILE", root.join("storage.lock"))
        .env("ION_OF_NOTES_BACKUP_JOB_LOCK_FILE", root.join("job.lock"))
        .env("RESTIC_REPOSITORY", "sftp:backup@example.invalid:/srv/ion")
        .env("RESTIC_PASSWORD_FILE", &password)
        .env("FAKE_RESTIC_LOG", root.join("restic.log"))
        .env("FAKE_RESTIC_BUNDLE_PATH", root.join("bundle-path.txt"))
        .env("FAKE_RESTIC_FAIL", "23")
        .output()
        .expect("run failing restic job");
    assert!(!output.status.success());
    assert_eq!(output.status.code(), Some(23));
    let remaining = fs::read_dir(&staging)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(remaining, 0, "failed job must clean staging too");
    let _ = fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn restic_job_validates_configuration_and_rejects_overlap() {
    let root = common::temp_dir("restic-config");
    let (database, uploads) = seed_source(&root);
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    make_fake_restic(&bin, fake_restic_body());
    let log = root.join("restic.log");
    let staging = root.join("staging");
    let password = root.join("restic-password");
    fs::write(&password, b"secret").unwrap();
    make_private(&password);
    let base = |command: &mut Command| {
        command
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    bin.display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .env(
                "ION_OF_NOTES_SERVER_BIN",
                env!("CARGO_BIN_EXE_ion-of-notes-server"),
            )
            .env("ION_OF_NOTES_DATABASE", &database)
            .env("ION_OF_NOTES_UPLOADS", &uploads)
            .env("ION_OF_NOTES_BACKUP_STAGING", &staging)
            .env("ION_OF_NOTES_BACKUP_LOCK_FILE", root.join("storage.lock"))
            .env("ION_OF_NOTES_BACKUP_JOB_LOCK_FILE", root.join("job.lock"))
            .env("RESTIC_REPOSITORY", "sftp:backup@example.invalid:/srv/ion")
            .env("RESTIC_PASSWORD_FILE", &password)
            .env("FAKE_RESTIC_LOG", &log)
            .env("FAKE_RESTIC_BUNDLE_PATH", root.join("bundle-path.txt"));
    };
    let mut missing_password = Command::new("bash");
    missing_password.arg(script());
    base(&mut missing_password);
    missing_password.env("RESTIC_PASSWORD_FILE", root.join("absent"));
    let output = missing_password.output().unwrap();
    assert!(!output.status.success());
    assert!(!log.exists(), "restic must not run with missing password");

    let mut missing_repo = Command::new("bash");
    missing_repo.arg(script());
    base(&mut missing_repo);
    missing_repo.env("RESTIC_REPOSITORY", "");
    let output = missing_repo.output().unwrap();
    assert!(!output.status.success());
    assert!(!log.exists(), "restic must not run without repository");

    let entered = root.join("entered");
    let mut first = Command::new("bash");
    first.arg(script());
    base(&mut first);
    first.env("FAKE_RESTIC_SLEEP", "1");
    first.env("FAKE_RESTIC_ENTERED", &entered);
    let mut child = first.spawn().unwrap();
    for _ in 0..100 {
        if entered.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(entered.exists(), "first job did not reach restic");
    let mut second = Command::new("bash");
    second.arg(script());
    base(&mut second);
    let second_output = second.output().unwrap();
    assert!(
        !second_output.status.success(),
        "concurrent backup job must be rejected"
    );
    assert!(String::from_utf8_lossy(&second_output.stderr).contains("already running"));
    assert!(child.wait().unwrap().success());
    let _ = fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn restic_job_round_trips_with_a_real_repository_when_enabled() {
    if std::env::var("ION_OF_NOTES_RESTIC_SMOKE").as_deref() != Ok("1") {
        eprintln!("SKIPPED: set ION_OF_NOTES_RESTIC_SMOKE=1 to exercise a real Restic repository");
        return;
    }
    let root = common::temp_dir("restic-real-smoke");
    let (database, uploads) = seed_source(&root);
    let repository = root.join("repo");
    fs::create_dir_all(&repository).unwrap();
    let password = root.join("restic-password");
    fs::write(&password, b"real-restic-smoke-password").unwrap();
    make_private(&password);
    let staging = root.join("staging");
    let output = Command::new("bash")
        .arg(script())
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env(
            "ION_OF_NOTES_SERVER_BIN",
            env!("CARGO_BIN_EXE_ion-of-notes-server"),
        )
        .env("ION_OF_NOTES_DATABASE", &database)
        .env("ION_OF_NOTES_UPLOADS", &uploads)
        .env("ION_OF_NOTES_BACKUP_STAGING", &staging)
        .env("ION_OF_NOTES_BACKUP_LOCK_FILE", root.join("storage.lock"))
        .env("ION_OF_NOTES_BACKUP_JOB_LOCK_FILE", root.join("job.lock"))
        .env("ION_OF_NOTES_BACKUP_HOST", "restic-real-smoke")
        .env("RESTIC_REPOSITORY", &repository)
        .env("RESTIC_PASSWORD_FILE", &password)
        .output()
        .expect("run real restic job");
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let snapshots = Command::new("restic")
        .args(["snapshots", "--json", "--no-lock"])
        .env("RESTIC_REPOSITORY", &repository)
        .env("RESTIC_PASSWORD_FILE", &password)
        .output()
        .expect("list restic snapshots");
    assert!(
        snapshots.status.success(),
        "{}",
        String::from_utf8_lossy(&snapshots.stderr)
    );
    let parsed: serde_json::Value = serde_json::from_slice(&snapshots.stdout).unwrap();
    assert!(
        parsed
            .as_array()
            .is_some_and(|items| items.iter().any(|item| {
                item.get("hostname").and_then(|v| v.as_str()) == Some("restic-real-smoke")
            })),
        "real restic snapshot missing: {parsed}"
    );
    let _ = fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn restic_maintenance_requires_admin_credentials_and_applies_retention() {
    let root = common::temp_dir("restic-maintenance");
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let fake = r#"#!/bin/sh
set -eu
printf '%s\n' "$@" >> "$FAKE_RESTIC_LOG"
if [ -n "${FAKE_RESTIC_FAIL:-}" ]; then exit "$FAKE_RESTIC_FAIL"; fi
"#;
    make_fake_restic(&bin, fake);
    let log = root.join("restic.log");
    let password = root.join("admin-password");
    fs::write(&password, b"admin-repo-password").unwrap();
    make_private(&password);
    let backup_password = root.join("backup-password");
    fs::write(&backup_password, b"backup-repo-password").unwrap();
    make_private(&backup_password);
    let maintenance =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/backup-restic-maintenance.sh");
    assert!(maintenance.is_file(), "maintenance script is missing");
    let base = |command: &mut Command| {
        command
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    bin.display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .env("FAKE_RESTIC_LOG", &log)
            .env("RESTIC_REPOSITORY", "sftp:backup@example.invalid:/srv/ion")
            .env("RESTIC_PASSWORD_FILE", &backup_password)
            .env("ION_OF_NOTES_BACKUP_JOB_LOCK_FILE", root.join("job.lock"));
    };
    let mut routine_only = Command::new("bash");
    routine_only.arg(&maintenance);
    base(&mut routine_only);
    let output = routine_only.output().unwrap();
    assert!(
        !output.status.success(),
        "maintenance must not run with routine backup credentials only"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("ION_OF_NOTES_RESTIC_ADMIN"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!log.exists(), "restic must not run without admin config");

    let mut run = Command::new("bash");
    run.arg(&maintenance);
    base(&mut run);
    run.env(
        "ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY",
        "sftp:admin@example.invalid:/srv/ion",
    )
    .env("ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE", &password)
    .env("ION_OF_NOTES_BACKUP_KEEP_DAILY", "2")
    .env("ION_OF_NOTES_BACKUP_KEEP_WEEKLY", "3")
    .env("ION_OF_NOTES_BACKUP_KEEP_MONTHLY", "4")
    .env("ION_OF_NOTES_BACKUP_KEEP_YEARLY", "5")
    .env("ION_OF_NOTES_RESTIC_CHECK_SUBSET", "10%");
    let output = run.output().unwrap();
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let args = fs::read_to_string(&log).unwrap();
    assert!(args.contains("check"), "{args}");
    assert!(args.contains("--read-data-subset=10%"), "{args}");
    assert!(args.contains("forget"), "{args}");
    assert!(args.contains("--tag\nion-of-notes"), "{args}");
    for flag in [
        "--keep-last",
        "--keep-daily",
        "--keep-weekly",
        "--keep-monthly",
        "--keep-yearly",
        "--prune",
    ] {
        assert!(args.contains(flag), "maintenance missing {flag}: {args}");
    }
    for value in ["\n2\n", "\n3\n", "\n4\n", "\n5\n"] {
        assert!(args.contains(value), "custom retention not applied: {args}");
    }
    assert!(!args.contains("backup-repo-password"));
    assert!(!args.contains("admin-repo-password"));

    fs::remove_file(&log).unwrap();
    let mut invalid = Command::new("bash");
    invalid.arg(&maintenance);
    base(&mut invalid);
    invalid
        .env(
            "ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY",
            "sftp:admin@example.invalid:/srv/ion",
        )
        .env("ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE", &password)
        .env("ION_OF_NOTES_BACKUP_KEEP_DAILY", "zero");
    let output = invalid.output().unwrap();
    assert!(!output.status.success());
    assert!(!log.exists(), "invalid policy must not invoke restic");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn restic_scripts_separate_snapshot_and_maintenance_credentials() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let backup = fs::read_to_string(root.join("scripts/backup-restic.sh")).unwrap();
    assert!(!backup.contains("forget"), "backup job must not prune");
    assert!(!backup.contains(" prune"), "backup job must not prune");
    assert!(
        backup.contains("ION_OF_NOTES_RESTIC_SSH_COMMAND"),
        "backup job must allow an explicit SFTP ssh command"
    );
    let maintenance =
        fs::read_to_string(root.join("scripts/backup-restic-maintenance.sh")).unwrap();
    for required in [
        "ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY",
        "ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE",
        "--keep-daily",
        "14",
        "--keep-weekly",
        "--keep-monthly",
        "--keep-yearly",
        "--prune",
        "flock",
        "umask 077",
    ] {
        assert!(
            maintenance.contains(required),
            "maintenance script missing {required}"
        );
    }
    let dockerfile = fs::read_to_string(root.join("Dockerfile")).unwrap();
    assert!(dockerfile.contains("backup-restic-maintenance"));
    let docs = fs::read_to_string(root.join("docs/deployment.md")).unwrap();
    let lower = docs.to_lowercase();
    for required in [
        "rest-server --append-only",
        "object lock",
        "snapshots",
        "separate",
        "keep-daily",
        "6 hours",
    ] {
        assert!(
            lower.contains(&required.to_lowercase()),
            "deployment docs missing immutability/retention term {required}"
        );
    }
}
