mod common;

use ion_of_notes::model::Workspace;
use ion_of_notes::ops::backup_workspace;
use ion_of_notes::store::SqliteStore;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/bash/backup-restic.sh")
}

#[test]
fn backup_image_and_profile_document_external_restic_job() {
    assert_eq!(
        include_str!("../Dockerfile")
            .matches("chown ion:ion /data-lock")
            .count(),
        2
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = fs::read_to_string(root.join("scripts/bash/backup-restic.sh")).unwrap();
    for required in [
        "--backup-workspace",
        "COMMITTED",
        "manifest.json",
        "restic backup",
        "ION_OF_NOTES_BACKUP_TAG",
        "--tag \"$TAG\"",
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
    let docs = fs::read_to_string(root.join("docs/operations/deployment.md")).unwrap();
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
    let mut workspace = Workspace::seed("restic job test");
    workspace.version = 7;
    SqliteStore::open(&database)
        .unwrap()
        .persist_workspace(&workspace)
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

    // Replace sleep with a deterministic lock probe that ends the loop.
    use std::os::unix::fs::PermissionsExt;
    let probe = bin.join("sleep");
    fs::write(
        &probe,
        r#"#!/bin/sh
flock -n "$ION_OF_NOTES_BACKUP_JOB_LOCK_FILE" true && exit 41
exit 42
"#,
    )
    .unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o700)).unwrap();
    let mut continuous = Command::new("bash");
    base(&mut continuous);
    let status = continuous.arg(script()).arg("--loop").status().unwrap();
    assert_eq!(status.code(), Some(41));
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
    assert!(
        Command::new("restic")
            .arg("init")
            .env("RESTIC_REPOSITORY", &repository)
            .env("RESTIC_PASSWORD_FILE", &password)
            .status()
            .unwrap()
            .success()
    );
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
    let drill = Command::new(env!("CARGO_BIN_EXE_ion-of-notes-server"))
        .arg("--verify-restic-backup")
        .env("RESTIC_REPOSITORY", &repository)
        .env("RESTIC_PASSWORD_FILE", &password)
        .env("ION_OF_NOTES_RESTORE_DRILL_TMP", &root)
        .output()
        .unwrap();
    assert!(
        drill.status.success(),
        "{}",
        String::from_utf8_lossy(&drill.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&drill.stdout).unwrap();
    assert_eq!(report["workspace_revision"], 7);
    assert_eq!(report["snapshot_id"], parsed[0]["id"]);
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
        Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/bash/backup-restic-maintenance.sh");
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
    assert!(args.contains("--group-by\nhost,tags"), "{args}");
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
    let backup = fs::read_to_string(root.join("scripts/bash/backup-restic.sh")).unwrap();
    assert!(!backup.contains("forget"), "backup job must not prune");
    assert!(!backup.contains(" prune"), "backup job must not prune");
    assert!(
        backup.contains("ION_OF_NOTES_RESTIC_SSH_COMMAND"),
        "backup job must allow an explicit SFTP ssh command"
    );
    let maintenance =
        fs::read_to_string(root.join("scripts/bash/backup-restic-maintenance.sh")).unwrap();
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
    let docs = fs::read_to_string(root.join("docs/operations/deployment.md")).unwrap();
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

#[cfg(unix)]
fn write_fake_drill_restic(path: &Path, log: &Path, snapshots: &Path, bundle: &Path, tamper: bool) {
    use std::os::unix::fs::PermissionsExt;
    let tamper_line = if tamper {
        r#"printf 'tamper' >> "$target/restored-tree/bundle/database.sqlite3""#
    } else {
        ":"
    };
    let body = format!(
        r#"#!/bin/sh
set -eu
printf '%s\n' "$@" >> '{}'
case " $* " in
  *" snapshots "*)
    cat '{}'
    ;;
  *" restore "*)
    prev=""
    target=""
    for arg in "$@"; do
      if [ "$prev" = "--target" ]; then target="$arg"; fi
      prev="$arg"
    done
    if [ -z "$target" ]; then exit 90; fi
    mkdir -p "$target/restored-tree"
    cp -R '{}' "$target/restored-tree/bundle"
    {}
    ;;
  *) exit 91 ;;
esac
"#,
        log.display(),
        snapshots.display(),
        bundle.display(),
        tamper_line
    );
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
#[test]
fn restore_drill_selects_snapshots_verifies_bundle_and_writes_status_metrics() {
    use ion_of_notes::ops::{ResticDrillConfig, run_restic_restore_drill};
    use std::os::unix::fs::PermissionsExt;

    let root = common::temp_dir("restore-drill-success");
    let (database, uploads) = seed_source(&root);
    let fixture_bundle = root.join("fixture-bundle");
    backup_workspace(&database, &uploads, &fixture_bundle).unwrap();
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let password = root.join("restic-password");
    fs::write(&password, b"drill-secret").unwrap();
    make_private(&password);
    let older = "a".repeat(64);
    let newer = "b".repeat(64);
    let snapshots = root.join("snapshots.json");
    fs::write(
        &snapshots,
        format!(
            r#"[{{"id":"{older}","short_id":"{}","time":"2026-12-27T00:00:00Z","hostname":"host","paths":["/staging/old/bundle"],"tags":["ion-of-notes"]}},{{"id":"{newer}","short_id":"{}","time":"2026-12-28T00:00:00Z","hostname":"host","paths":["/staging/new/bundle"],"tags":["ion-of-notes"]}}]"#,
            &older[..8],
            &newer[..8]
        ),
    )
    .unwrap();
    let log = root.join("restic.log");
    write_fake_drill_restic(
        &bin.join("restic"),
        &log,
        &snapshots,
        &fixture_bundle,
        false,
    );
    let temp_root = root.join("drill-tmp");
    let status = root.join("status.json");
    let metrics = root.join("drill.prom");
    let config = |offset: usize, snapshot: Option<&str>, restic: PathBuf| ResticDrillConfig {
        repository: "sftp:backup@example.invalid:/srv/ion".into(),
        password_file: password.clone(),
        snapshot: snapshot.map(str::to_string),
        snapshot_offset: offset,
        restic_binary: restic,
        ssh_command: Some("ssh -o StrictHostKeyChecking=yes backup@example.invalid -s sftp".into()),
        status_file: Some(status.clone()),
        metrics_file: Some(metrics.clone()),
        temp_root: Some(temp_root.clone()),
    };

    let report =
        run_restic_restore_drill(&config(0, None, bin.join("restic"))).expect("latest drill");
    assert_eq!(report.snapshot_id, newer);
    assert!(report.success);
    assert!(report.workspace_revision > 0);
    assert!(report.schema_version > 0);
    assert_eq!(report.uploads, 0);
    assert_eq!(
        fs::read_dir(&temp_root)
            .map(|entries| entries.count())
            .unwrap_or(0),
        0,
        "drill temp directories must be cleaned"
    );
    let log_text = fs::read_to_string(&log).unwrap();
    for expected in [
        "snapshots",
        "--json",
        "restore",
        newer.as_str(),
        "--target",
        "sftp.command=ssh",
    ] {
        assert!(log_text.contains(expected), "{log_text}");
    }
    let status_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&status).unwrap()).unwrap();
    assert_eq!(status_json["success"], true);
    assert_eq!(status_json["snapshot_id"], newer);
    assert!(status_json.get("error").is_none());
    assert_eq!(
        fs::metadata(&status).unwrap().permissions().mode() & 0o077,
        0,
        "status file must be private"
    );
    let metrics_text = fs::read_to_string(&metrics).unwrap();
    for required in [
        "ion_of_notes_backup_restore_drill_success 1",
        "ion_of_notes_backup_restore_drill_duration_seconds",
        "ion_of_notes_backup_restore_drill_last_completed_timestamp_seconds",
    ] {
        assert!(metrics_text.contains(required), "{metrics_text}");
    }

    let older_report =
        run_restic_restore_drill(&config(1, None, bin.join("restic"))).expect("older drill");
    assert_eq!(older_report.snapshot_id, older);
    let explicit_report =
        run_restic_restore_drill(&config(0, Some(&older[..8]), bin.join("restic")))
            .expect("explicit snapshot drill");
    assert_eq!(explicit_report.snapshot_id, older);

    let tamper_bin = root.join("tamper-bin");
    fs::create_dir_all(&tamper_bin).unwrap();
    let tamper_restic = tamper_bin.join("restic");
    write_fake_drill_restic(&tamper_restic, &log, &snapshots, &fixture_bundle, true);
    fs::write(&metrics, "old").unwrap();
    let error = run_restic_restore_drill(&config(0, None, tamper_restic))
        .expect_err("tampered restored bundle must fail");
    assert!(
        error.to_string().contains("integrity")
            || error.to_string().contains("manifest")
            || error.to_string().contains("verify"),
        "{error}"
    );
    let failed_status: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&status).unwrap()).unwrap();
    assert_eq!(failed_status["success"], false);
    assert!(
        failed_status["error"]
            .as_str()
            .is_some_and(|error| !error.is_empty())
    );
    let failure_metrics = fs::read_to_string(&metrics).unwrap();
    assert!(failure_metrics.contains("ion_of_notes_backup_restore_drill_success 0"));
    assert_eq!(
        fs::read_dir(&temp_root)
            .map(|entries| entries.count())
            .unwrap_or(0),
        0,
        "failed drill must clean temporary directories"
    );
    let _ = fs::remove_dir_all(root);
}

#[cfg(unix)]
#[test]
fn restore_drill_cli_reports_success_and_missing_snapshot_failure() {
    use std::os::unix::fs::PermissionsExt;

    let root = common::temp_dir("restore-drill-cli");
    let (database, uploads) = seed_source(&root);
    let fixture_bundle = root.join("fixture-bundle");
    backup_workspace(&database, &uploads, &fixture_bundle).unwrap();
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let password = root.join("restic-password");
    fs::write(&password, b"drill-secret").unwrap();
    make_private(&password);
    let snapshot = "c".repeat(64);
    let snapshots = root.join("snapshots.json");
    fs::write(
        &snapshots,
        format!(
            r#"[{{"id":"{snapshot}","short_id":"{}","time":"2026-12-28T00:00:00Z","hostname":"host","paths":["/staging/new/bundle"],"tags":["ion-of-notes"]}}]"#,
            &snapshot[..8]
        ),
    )
    .unwrap();
    let log = root.join("restic.log");
    write_fake_drill_restic(
        &bin.join("restic"),
        &log,
        &snapshots,
        &fixture_bundle,
        false,
    );
    let temp_root = root.join("drill-tmp");
    let status = root.join("status.json");
    let metrics = root.join("drill.prom");
    let command = |env_overrides: &[(&str, String)]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ion-of-notes-server"));
        command
            .arg("--verify-restic-backup")
            .env("RESTIC_REPOSITORY", "sftp:backup@example.invalid:/srv/ion")
            .env("RESTIC_PASSWORD_FILE", &password)
            .env("ION_OF_NOTES_RESTIC_BIN", bin.join("restic"))
            .env("ION_OF_NOTES_BACKUP_STATUS_FILE", &status)
            .env("ION_OF_NOTES_BACKUP_METRICS_FILE", &metrics)
            .env("ION_OF_NOTES_RESTORE_DRILL_TMP", &temp_root);
        for (key, value) in env_overrides {
            command.env(key, value);
        }
        command
    };
    let output = command(&[]).output().unwrap();
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let printed: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("drill prints JSON report");
    assert_eq!(printed["success"], true);
    assert_eq!(printed["snapshot_id"], snapshot);
    assert!(status.exists());
    assert!(fs::metadata(&status).unwrap().permissions().mode() & 0o077 == 0);
    assert!(
        fs::read_to_string(&metrics)
            .unwrap()
            .contains("ion_of_notes_backup_restore_drill_success 1")
    );

    let missing_snapshot = "d".repeat(64);
    let missing = command(&[("ION_OF_NOTES_RESTIC_SNAPSHOT", missing_snapshot)])
        .output()
        .unwrap();
    assert!(!missing.status.success());
    let failed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&status).unwrap()).unwrap();
    assert_eq!(failed["success"], false);
    assert!(
        failed["error"]
            .as_str()
            .is_some_and(|error| error.contains("snapshot")),
        "{failed}"
    );
    assert_eq!(
        fs::read_dir(&temp_root)
            .map(|entries| entries.count())
            .unwrap_or(0),
        0
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn restore_drill_docs_cover_metrics_alerts_and_weekly_schedule() {
    let docs = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/operations/deployment.md"),
    )
    .unwrap();
    for required in [
        "--verify-restic-backup",
        "ION_OF_NOTES_BACKUP_STATUS_FILE",
        "ION_OF_NOTES_BACKUP_METRICS_FILE",
        "ion_of_notes_backup_restore_drill_success",
        "ion_of_notes_backup_restore_drill_duration_seconds",
        "ion_of_notes_backup_restore_drill_last_completed_timestamp_seconds",
        "ION_OF_NOTES_RESTORE_DRILL_OFFSET",
        "OnFailure=",
        "Weekly",
    ] {
        assert!(
            docs.contains(required),
            "deployment docs missing {required}"
        );
    }
}

#[cfg(unix)]
#[test]
fn restic_backup_and_maintenance_support_extended_configuration() {
    let root = common::temp_dir("restic-configurable");
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    make_fake_restic(
        &bin,
        r#"#!/bin/sh
printf '%s\n' "$@" >> "$FAKE_RESTIC_LOG"
"#,
    );
    let password = root.join("admin-password");
    fs::write(&password, b"admin-password").unwrap();
    make_private(&password);
    let output = Command::new("bash")
        .arg(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/bash/backup-restic-maintenance.sh"),
        )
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
            "ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY",
            "sftp:admin@example.invalid:/srv/ion",
        )
        .env("ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE", &password)
        .env("ION_OF_NOTES_BACKUP_JOB_LOCK_FILE", root.join("job.lock"))
        .env("ION_OF_NOTES_BACKUP_TAG", "custom-tag")
        .env("ION_OF_NOTES_BACKUP_KEEP_HOURLY", "6")
        .env("ION_OF_NOTES_BACKUP_KEEP_WITHIN", "2w")
        .env("ION_OF_NOTES_RESTIC_DRY_RUN", "1")
        .env("FAKE_RESTIC_LOG", root.join("restic.log"))
        .output()
        .expect("run extended maintenance");
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let args = fs::read_to_string(root.join("restic.log")).unwrap();
    for expected in [
        "--tag\ncustom-tag",
        "--keep-hourly\n6",
        "--keep-within\n2w",
        "--dry-run",
    ] {
        assert!(args.contains(expected), "missing {expected}: {args}");
    }

    fs::remove_file(root.join("restic.log")).unwrap();
    let invalid = Command::new("bash")
        .arg(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/bash/backup-restic-maintenance.sh"),
        )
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
            "ION_OF_NOTES_RESTIC_ADMIN_REPOSITORY",
            "sftp:admin@example.invalid:/srv/ion",
        )
        .env("ION_OF_NOTES_RESTIC_ADMIN_PASSWORD_FILE", &password)
        .env("ION_OF_NOTES_BACKUP_JOB_LOCK_FILE", root.join("job.lock"))
        .env("ION_OF_NOTES_BACKUP_KEEP_WITHIN", "not-a-duration")
        .env("FAKE_RESTIC_LOG", root.join("restic.log"))
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    assert!(!root.join("restic.log").exists());

    let backup_script = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/bash/backup-restic.sh"),
    )
    .unwrap();
    for required in [
        "ION_OF_NOTES_BACKUP_TAG",
        "--tag \"$TAG\"",
        "ION_OF_NOTES_BACKUP_KEEP_HOURLY",
        "ION_OF_NOTES_BACKUP_KEEP_WITHIN",
        "ION_OF_NOTES_RESTIC_DRY_RUN",
        "--dry-run",
    ] {
        assert!(
            backup_script.contains(required)
                || fs::read_to_string(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("scripts/bash/backup-restic-maintenance.sh")
                )
                .unwrap()
                .contains(required),
            "scripts missing extended config {required}"
        );
    }
    let docs = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/operations/deployment.md"),
    )
    .unwrap();
    for required in [
        "ION_OF_NOTES_BACKUP_TAG",
        "ION_OF_NOTES_BACKUP_KEEP_HOURLY",
        "ION_OF_NOTES_BACKUP_KEEP_WITHIN",
        "ION_OF_NOTES_RESTIC_DRY_RUN",
        "ION_OF_NOTES_BACKUP_INTERVAL_SECS",
    ] {
        assert!(
            docs.contains(required),
            "deployment docs missing {required}"
        );
    }
    let _ = fs::remove_dir_all(root);
}
