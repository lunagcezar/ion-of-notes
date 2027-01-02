//! Deployment and tooling drift tests for specs 048, 050-053 and 056.
//!
//! These files are configuration, not Rust logic. The tests read the shipped
//! artifacts and assert the security-critical contracts so a refactor cannot
//! silently drop the non-root user, the read-only root, the healthcheck, the
//! TLS proxy or the pinned toolchain.

use std::fs;
use std::path::PathBuf;

fn read(path: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    fs::read_to_string(root.join(path)).unwrap_or_else(|error| {
        panic!("cannot read {path}: {error}");
    })
}

#[test]
fn server_image_is_multi_stage_non_root_and_health_checked() {
    let dockerfile = read("Dockerfile");
    assert!(dockerfile.contains("FROM rust:"));
    assert!(dockerfile.contains("FROM debian:"));
    assert!(dockerfile.contains("--no-default-features --bin ion-of-notes-server"));
    assert!(dockerfile.contains("USER ion"));
    assert!(dockerfile.contains("HEALTHCHECK"));
    assert!(dockerfile.contains("/health"));
    assert!(dockerfile.contains("--database"));
    assert!(
        dockerfile.contains("ION_OF_NOTES_DATA_DIR=/data"),
        "server image must keep uploads and session data on /data"
    );
    for compose in ["compose.yml", "compose.prod.yml"] {
        let compose = read(compose);
        assert!(
            compose.contains("ION_OF_NOTES_DATA_DIR: /data"),
            "{compose} must set the application data root to /data"
        );
    }
    let smoke = read("scripts/smoke_upload_persistence.py");
    assert!(smoke.contains("/api/v2/media/video"));
    assert!(smoke.contains("docker(\"rm\""));
    assert!(smoke.contains("/api/v2/media/blob/"));
}

#[test]
fn docker_recovery_rehearses_complete_bundles_before_release() {
    let rehearsal = read("scripts/smoke_backup_restore.py");
    for required in [
        "--backup-workspace",
        "--restore-workspace",
        "/api/v2/media/blob/",
        "second-bundle",
    ] {
        assert!(
            rehearsal.contains(required),
            "missing recovery check: {required}"
        );
    }
    for wrapper in [
        "scripts/bash/smoke-backup-restore.sh",
        "scripts/powershell/smoke-backup-restore.ps1",
    ] {
        assert!(read(wrapper).contains("smoke_backup_restore.py"));
    }
    let production = read("compose.prod.yml");
    let backup = production
        .split_once("  backup:")
        .expect("production backup profile")
        .1;
    assert!(backup.contains("--backup-workspace"));
    assert!(backup.contains("/data/ion-of-notes/uploads"));
    assert!(!backup.contains(".backup '"));
    assert!(!backup.contains("apk add --no-cache sqlite"));
    let rehearsal = read("scripts/smoke_backup_restore.py");
    assert!(rehearsal.contains("compose.yml"));
    assert!(rehearsal.contains("compose.prod.yml"));
    assert!(rehearsal.contains("--backup-workspace"));
    assert!(!rehearsal.contains("ION_OF_NOTES_DATA_DIR=/data]"));
    let ci = read(".github/workflows/ci.yml");
    assert!(ci.contains("schedule:"));
    assert!(ci.contains("bash scripts/bash/smoke-backup-restore.sh"));
    assert!(
        read(".github/workflows/release.yml").contains("bash scripts/bash/smoke-backup-restore.sh")
    );
}

#[cfg(unix)]
#[test]
fn android_package_skip_build_preserves_existing_apk_on_failure() {
    use std::process::Command;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let temp = std::env::temp_dir().join(format!(
        "ion-pkg-skip-build-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&temp).unwrap();
    let apk = temp.join("ion-of-notes.apk");
    fs::write(&apk, b"fixture apk").unwrap();
    let output = Command::new("bash")
        .arg(root.join("scripts/bash/package-android.sh"))
        .args([
            "--profile",
            "release",
            "--abi",
            "arm64-v8a",
            "--output-dir",
            temp.to_str().unwrap(),
            "--skip-build",
        ])
        .env("ION_OF_NOTES_DIST_DIR", temp.join("dist"))
        .current_dir(&root)
        .output()
        .expect("run package-android.sh");
    assert!(!output.status.success(), "missing release server must fail");
    assert_eq!(
        fs::read(&apk).expect("existing APK must survive failed --skip-build"),
        b"fixture apk"
    );
    assert!(
        !temp.join("dist").exists(),
        "failed packaging must not publish an archive"
    );
    fs::remove_dir_all(temp).unwrap();
}

#[test]
fn package_manifest_verifies_directory_and_archive_identity() {
    use std::process::Command;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let temp = std::env::temp_dir().join(format!(
        "ion-pkg-manifest-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let package = temp.join("package");
    fs::create_dir_all(package.join("licenses")).unwrap();
    fs::write(package.join("ion-of-notes.apk"), b"apk bytes").unwrap();
    fs::write(package.join("ion-of-notes-server"), b"server bytes").unwrap();
    fs::write(package.join("licenses/LICENSE"), b"license").unwrap();
    let helper = root.join("scripts/package_manifest.py");
    use sha2::{Digest, Sha256};
    let apk_hash = format!("{:x}", Sha256::digest(b"apk bytes"));
    let write_manifest = |tested: &str| {
        Command::new("python3")
            .arg(&helper)
            .args([
                "write",
                "--root",
                root.to_str().unwrap(),
                "--out",
                package.to_str().unwrap(),
                "--platform",
                "android",
                "--version",
                "0.1.0",
                "--profile",
                "debug",
                "--target",
                "aarch64-linux-android",
                "--abi",
                "arm64-v8a",
                "--features",
                "postgres,redis",
                "--tested-sha256",
                tested,
            ])
            .output()
            .expect("write manifest")
    };
    let write = write_manifest(&apk_hash);
    assert!(
        write.status.success(),
        "{:?}",
        String::from_utf8_lossy(&write.stderr)
    );
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(package.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["platform"], "android");
    assert!(manifest["source_commit"].as_str().is_some());
    assert!(manifest["source_dirty"].is_boolean());
    assert!(manifest["toolchain"].as_str().is_some());
    assert_eq!(manifest["features"], "postgres,redis");
    assert_eq!(manifest["tested_artifact_sha256"], apk_hash);
    assert_eq!(manifest["tested_artifact_path"], "ion-of-notes.apk");
    assert!(
        manifest["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|artifact| artifact["path"] == "ion-of-notes.apk")
    );
    let archive = temp.join("package.tar.gz");
    let tar = Command::new("tar")
        .args([
            "-czf",
            archive.to_str().unwrap(),
            "-C",
            package.to_str().unwrap(),
            ".",
        ])
        .output()
        .expect("tar package");
    assert!(tar.status.success());
    let verify = Command::new("python3")
        .arg(&helper)
        .args([
            "verify",
            "--out",
            package.to_str().unwrap(),
            "--archive",
            archive.to_str().unwrap(),
        ])
        .output()
        .expect("verify package");
    assert!(
        verify.status.success(),
        "{:?}",
        String::from_utf8_lossy(&verify.stderr)
    );
    let mismatched = write_manifest(&"0".repeat(64));
    assert!(
        mismatched.status.success(),
        "well-formed declared hash writes"
    );
    let mismatch = Command::new("python3")
        .arg(&helper)
        .args(["verify", "--out", package.to_str().unwrap()])
        .output()
        .expect("verify tested artifact mismatch");
    assert!(
        !mismatch.status.success(),
        "declared tested artifact hash must match the packaged artifact"
    );
    assert!(
        String::from_utf8_lossy(&mismatch.stderr).contains("tested artifact hash mismatch"),
        "unexpected mismatch error: {}",
        String::from_utf8_lossy(&mismatch.stderr)
    );
    assert!(write_manifest(&apk_hash).status.success());
    fs::write(package.join("ion-of-notes.apk"), b"tampered").unwrap();
    let failed = Command::new("python3")
        .arg(&helper)
        .args(["verify", "--out", package.to_str().unwrap()])
        .output()
        .expect("verify tampered package");
    assert!(
        !failed.status.success(),
        "manifest mismatch must fail verification"
    );
    fs::remove_dir_all(temp).unwrap();
}

#[cfg(unix)]
#[test]
fn package_publication_uses_one_generation_pointer_and_preserves_previous_on_failure() {
    use std::process::Command;

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let temp = std::env::temp_dir().join(format!(
        "ion-pkg-publish-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dist = temp.join("dist");
    let out = dist.join("linux-x86_64");
    let archive = dist.join("ion-of-notes-0.1.0-test-debug.tar.gz");
    fs::create_dir_all(&dist).unwrap();
    let helper = root.join("scripts/package_manifest.py");
    let publisher = root.join("scripts/package_publish.py");

    let make_package = |label: &str| {
        let package = temp.join(format!("stage-{label}"));
        let archive_tmp = dist.join(format!("archive-{label}.tmp"));
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("payload.txt"), label).unwrap();
        let write = Command::new("python3")
            .arg(&helper)
            .args([
                "write",
                "--root",
                root.to_str().unwrap(),
                "--out",
                package.to_str().unwrap(),
                "--platform",
                "linux",
                "--version",
                "0.1.0",
                "--profile",
                "debug",
                "--target",
                "x86_64-test",
            ])
            .output()
            .expect("write manifest");
        assert!(
            write.status.success(),
            "{:?}",
            String::from_utf8_lossy(&write.stderr)
        );
        let tar = Command::new("tar")
            .args([
                "-czf",
                archive_tmp.to_str().unwrap(),
                "-C",
                package.to_str().unwrap(),
                ".",
            ])
            .output()
            .expect("tar package");
        assert!(tar.status.success());
        (package, archive_tmp)
    };
    let publish = |package: &std::path::Path, archive_tmp: &std::path::Path| {
        Command::new("python3")
            .arg(&publisher)
            .args([
                "--package",
                package.to_str().unwrap(),
                "--archive-temp",
                archive_tmp.to_str().unwrap(),
                "--output-dir",
                out.to_str().unwrap(),
                "--archive",
                archive.to_str().unwrap(),
            ])
            .output()
            .expect("publish package")
    };
    let archive_payload = || {
        let output = Command::new("tar")
            .args(["-xOf", archive.to_str().unwrap(), "./payload.txt"])
            .output()
            .expect("read archive payload");
        assert!(
            output.status.success(),
            "{:?}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };

    if cfg!(target_os = "linux") {
        let (legacy, legacy_archive) = make_package("legacy");
        fs::rename(legacy, &out).unwrap();
        fs::rename(legacy_archive, &archive).unwrap();
        let interruption = Command::new("python3")
            .arg("-c")
            .arg(
                r#"
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(sys.argv[1]).parent))
import package_publish

out, archive = map(Path, sys.argv[2:])
replace = package_publish.replace_symlink

def interrupt(link, target):
    if link == archive:
        os._exit(81)
    return replace(link, target)

package_publish.replace_symlink = interrupt
package_publish.migrate_legacy(out, archive, package_publish.release_root_for(out, archive))
"#,
            )
            .args([&publisher, &out, &archive])
            .output()
            .unwrap();
        assert_eq!(
            interruption.status.code(),
            Some(81),
            "{}",
            String::from_utf8_lossy(&interruption.stderr)
        );
        assert_eq!(
            fs::read_to_string(out.join("payload.txt")).unwrap(),
            "legacy"
        );
        assert_eq!(archive_payload(), "legacy");
    }

    let (v1, v1_archive) = make_package("v1");
    let first = publish(&v1, &v1_archive);
    assert!(
        first.status.success(),
        "{:?}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(fs::read_to_string(out.join("payload.txt")).unwrap(), "v1");
    assert_eq!(archive_payload(), "v1");
    assert!(fs::symlink_metadata(&out).unwrap().file_type().is_symlink());
    assert!(
        fs::symlink_metadata(&archive)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let v1_generation = fs::canonicalize(&out)
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    assert_eq!(
        fs::canonicalize(&archive).unwrap().parent().unwrap(),
        v1_generation
    );

    let (v2_bad, v2_bad_archive) = make_package("v2-bad");
    fs::write(&v2_bad_archive, b"corrupted archive").unwrap();
    let failed = publish(&v2_bad, &v2_bad_archive);
    assert!(
        !failed.status.success(),
        "corrupt archive must fail publication"
    );
    assert_eq!(fs::read_to_string(out.join("payload.txt")).unwrap(), "v1");
    assert_eq!(archive_payload(), "v1");
    assert_eq!(
        fs::canonicalize(&out).unwrap().parent().unwrap(),
        v1_generation
    );

    let (v2, v2_archive) = make_package("v2");
    let second = publish(&v2, &v2_archive);
    assert!(
        second.status.success(),
        "{:?}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(fs::read_to_string(out.join("payload.txt")).unwrap(), "v2");
    assert_eq!(archive_payload(), "v2");
    let v2_generation = fs::canonicalize(&out)
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    assert_eq!(
        fs::canonicalize(&archive).unwrap().parent().unwrap(),
        v2_generation
    );
    assert_ne!(v1_generation, v2_generation);
    let verify = Command::new("python3")
        .arg(&helper)
        .args([
            "verify",
            "--out",
            out.to_str().unwrap(),
            "--archive",
            archive.to_str().unwrap(),
        ])
        .output()
        .expect("verify published package");
    assert!(
        verify.status.success(),
        "{:?}",
        String::from_utf8_lossy(&verify.stderr)
    );
    fs::remove_dir_all(temp).unwrap();
}

#[cfg(unix)]
#[test]
fn fallback_publication_recovers_after_abrupt_exit() {
    use std::process::Command;

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let temp = std::env::temp_dir().join(format!(
        "ion-pkg-fallback-crash-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dist = temp.join("dist");
    let out = dist.join("windows-x86_64");
    let archive = dist.join("ion-of-notes-0.1.0-test.zip");
    fs::create_dir_all(&dist).unwrap();
    let helper = root.join("scripts/package_manifest.py");
    let publisher = root.join("scripts/package_publish.py");
    let make_package = |label: &str| {
        let package = temp.join(format!("stage-{label}"));
        let archive_tmp = dist.join(format!("archive-{label}.tmp"));
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("payload.txt"), label).unwrap();
        let write = Command::new("python3")
            .arg(&helper)
            .args([
                "write",
                "--root",
                root.to_str().unwrap(),
                "--out",
                package.to_str().unwrap(),
                "--platform",
                "windows",
                "--version",
                "0.1.0",
                "--profile",
                "debug",
                "--target",
                "x86_64-test",
            ])
            .output()
            .expect("write manifest");
        assert!(write.status.success());
        let zip = Command::new("python3")
            .arg(&helper)
            .args([
                "archive-zip",
                "--out",
                package.to_str().unwrap(),
                "--archive",
                archive_tmp.to_str().unwrap(),
            ])
            .output()
            .expect("zip package");
        assert!(zip.status.success());
        (package, archive_tmp)
    };
    let fallback = |package: &std::path::Path, archive_tmp: &std::path::Path| {
        let script = r#"
import sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).parent))
import package_publish
package_publish.publish_fallback(Path(sys.argv[2]), Path(sys.argv[3]), Path(sys.argv[4]), Path(sys.argv[5]))
"#;
        Command::new("python3")
            .arg("-c")
            .arg(script)
            .args([
                publisher.to_str().unwrap(),
                package.to_str().unwrap(),
                archive_tmp.to_str().unwrap(),
                out.to_str().unwrap(),
                archive.to_str().unwrap(),
            ])
            .output()
            .expect("fallback publish")
    };
    let payload = || {
        let output = Command::new("python3")
            .args([
                "-c",
                "import zipfile,sys; print(zipfile.ZipFile(sys.argv[1]).read('payload.txt').decode())",
                archive.to_str().unwrap(),
            ])
            .output()
            .expect("read zip payload");
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };

    let (v1, v1_archive) = make_package("v1");
    let first = fallback(&v1, &v1_archive);
    assert!(
        first.status.success(),
        "{:?}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(fs::read_to_string(out.join("payload.txt")).unwrap(), "v1");
    assert_eq!(payload(), "v1");

    let (v2, v2_archive) = make_package("v2");
    let crash = r#"
import os
import shutil
import sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).parent))
import package_publish
out = Path(sys.argv[4])
original = shutil.move
def interrupt(source, destination):
    result = original(source, destination)
    if Path(destination) == out:
        os._exit(74)
    return result
package_publish.shutil.move = interrupt
package_publish.publish_fallback(Path(sys.argv[2]), Path(sys.argv[3]), out, Path(sys.argv[5]))
"#;
    let interrupted = Command::new("python3")
        .arg("-c")
        .arg(crash)
        .args([
            publisher.to_str().unwrap(),
            v2.to_str().unwrap(),
            v2_archive.to_str().unwrap(),
            out.to_str().unwrap(),
            archive.to_str().unwrap(),
        ])
        .output()
        .expect("interrupted fallback publish");
    assert_eq!(interrupted.status.code(), Some(74));
    let recover = r#"
import sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).parent))
import package_publish
package_publish.recover_fallback(Path(sys.argv[2]), Path(sys.argv[3]))
"#;
    let recovered = Command::new("python3")
        .arg("-c")
        .arg(recover)
        .args([
            publisher.to_str().unwrap(),
            out.to_str().unwrap(),
            archive.to_str().unwrap(),
        ])
        .output()
        .expect("recover fallback publish");
    assert!(
        recovered.status.success(),
        "{:?}",
        String::from_utf8_lossy(&recovered.stderr)
    );
    assert_eq!(fs::read_to_string(out.join("payload.txt")).unwrap(), "v2");
    assert_eq!(payload(), "v2");
    let verify = Command::new("python3")
        .arg(&helper)
        .args([
            "verify",
            "--out",
            out.to_str().unwrap(),
            "--archive",
            archive.to_str().unwrap(),
        ])
        .output()
        .expect("verify recovered package");
    assert!(verify.status.success());

    let run_recovery = || {
        let output = Command::new("python3")
            .arg("-c")
            .arg(recover)
            .args([
                publisher.to_str().unwrap(),
                out.to_str().unwrap(),
                archive.to_str().unwrap(),
            ])
            .output()
            .expect("recover fallback publish");
        assert!(
            output.status.success(),
            "{:?}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let verify_current = || {
        let verify = Command::new("python3")
            .arg(&helper)
            .args([
                "verify",
                "--out",
                out.to_str().unwrap(),
                "--archive",
                archive.to_str().unwrap(),
            ])
            .output()
            .expect("verify recovered package");
        assert!(
            verify.status.success(),
            "{:?}",
            String::from_utf8_lossy(&verify.stderr)
        );
        let package_payload = fs::read_to_string(out.join("payload.txt")).unwrap();
        assert_eq!(payload(), package_payload);
        package_payload
    };
    let crash_template = r#"
import os
import shutil
import sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).parent))
import package_publish
out = Path(sys.argv[4])
archive = Path(sys.argv[5])
original = shutil.move
def interrupt(source, destination):
    source = Path(source)
    destination = Path(destination)
    result = original(source, destination)
    if CONDITION:
        os._exit(75)
    return result
package_publish.shutil.move = interrupt
package_publish.publish_fallback(Path(sys.argv[2]), Path(sys.argv[3]), out, archive)
"#;
    for (label, condition) in [
        ("v3", "source == out and '.backup.' in destination.name"),
        ("v4", "source == archive and '.backup.' in destination.name"),
        (
            "v5",
            "destination == archive and '.backup.' not in destination.name",
        ),
    ] {
        let (stage, stage_archive) = make_package(label);
        let crash = crash_template.replace("CONDITION", condition);
        let interrupted = Command::new("python3")
            .arg("-c")
            .arg(crash)
            .args([
                publisher.to_str().unwrap(),
                stage.to_str().unwrap(),
                stage_archive.to_str().unwrap(),
                out.to_str().unwrap(),
                archive.to_str().unwrap(),
            ])
            .output()
            .expect("interrupted fallback publish");
        assert_eq!(interrupted.status.code(), Some(75));
        run_recovery();
        let first = verify_current();
        run_recovery();
        let second = verify_current();
        assert_eq!(first, second, "repeated recovery must be idempotent");
        assert!(
            first == label || first == "v2" || first == "v3" || first == "v4",
            "recovery left an unexpected payload {first}"
        );
    }

    // Two fallback publishers must serialize through the publication lock:
    // while publisher A owns an in-progress journal, B waits; killing A lets B
    // recover the abandoned journal and publish its own complete generation.
    let (stage_a, archive_a) = make_package("v6");
    let ready = temp.join("publisher-a-ready");
    let pause_script = r#"
import sys
import time
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).parent))
import package_publish
ready = Path(sys.argv[6])
original = package_publish.write_fallback_journal
def pause_after_prepared(root, journal):
    original(root, journal)
    if journal.get("phase") == "prepared" and not ready.exists():
        ready.write_text(str(journal.get("owner", "")))
        time.sleep(60)
package_publish.write_fallback_journal = pause_after_prepared
package_publish.publish_fallback(Path(sys.argv[2]), Path(sys.argv[3]), Path(sys.argv[4]), Path(sys.argv[5]))
"#;
    let mut publisher_a = Command::new("python3")
        .arg("-c")
        .arg(pause_script)
        .args([
            publisher.to_str().unwrap(),
            stage_a.to_str().unwrap(),
            archive_a.to_str().unwrap(),
            out.to_str().unwrap(),
            archive.to_str().unwrap(),
            ready.to_str().unwrap(),
        ])
        .spawn()
        .expect("spawn publisher A");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !ready.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "publisher A did not write its prepared journal"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let (stage_b, archive_b) = make_package("v7");
    let mut publisher_b = Command::new("python3")
        .arg("-c")
        .arg(recover.replace(
            "package_publish.recover_fallback(Path(sys.argv[2]), Path(sys.argv[3]))",
            "package_publish.publish_fallback(Path(sys.argv[2]), Path(sys.argv[3]), Path(sys.argv[4]), Path(sys.argv[5]))",
        ).as_str())
        .args([
            publisher.to_str().unwrap(),
            stage_b.to_str().unwrap(),
            archive_b.to_str().unwrap(),
            out.to_str().unwrap(),
            archive.to_str().unwrap(),
        ])
        .spawn()
        .expect("spawn publisher B");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        publisher_b.try_wait().expect("poll publisher B").is_none(),
        "publisher B must wait for the active fallback publication lock"
    );
    publisher_a.kill().expect("kill publisher A");
    let _ = publisher_a.wait();
    let status_b = publisher_b.wait().expect("wait for publisher B");
    assert!(
        status_b.success(),
        "publisher B must recover the abandoned journal and publish V7"
    );
    assert_eq!(verify_current(), "v7");
    run_recovery();
    assert_eq!(verify_current(), "v7");
    fs::remove_dir_all(temp).unwrap();
}

#[test]
fn packaging_scripts_stage_transactionally_and_verify_manifests() {
    for pair in ["package-linux", "package-android", "package-windows"] {
        for dir in ["bash", "powershell"] {
            let ext = if dir == "bash" { "sh" } else { "ps1" };
            let text = read(&format!("scripts/{dir}/{pair}.{ext}"));
            assert!(
                text.contains("package_manifest.py"),
                "{pair}.{ext} must use the shared manifest helper"
            );
            assert!(
                text.contains("verify"),
                "{pair}.{ext} must verify before publishing"
            );
            assert!(
                text.contains("stage"),
                "{pair}.{ext} must stage output transactionally"
            );
            assert!(
                text.contains("tested-sha256") || text.contains("TestedSha256"),
                "{pair}.{ext} must record tested artifact identity"
            );
            assert!(
                text.contains("package_publish.py"),
                "{pair}.{ext} must publish through the recoverable generation helper"
            );
        }
    }
    let android = read("scripts/bash/package-android.sh");
    assert!(android.contains("existing_apk") && android.contains("cp \"$existing_apk\""));
    let android_ps = read("scripts/powershell/package-android.ps1");
    assert!(android_ps.contains("existingApk"));
    let helper = read("scripts/package_manifest.py");
    for field in [
        "source_commit",
        "source_dirty",
        "toolchain",
        "features",
        "tested_artifact_sha256",
        "tested_artifact_path",
    ] {
        assert!(helper.contains(field), "manifest helper missing {field}");
    }
}

#[test]
fn server_smoke_scripts_send_the_v2_version_header() {
    let bash = read("scripts/bash/smoke-server.sh");
    assert!(
        bash.contains("ion-of-notes-version: 2026-11-08") && bash.contains("/api/v2/workspace"),
        "bash smoke must send the required version header to v2 workspace"
    );
    let ps = read("scripts/powershell/smoke-server.ps1");
    assert!(
        ps.contains("ion-of-notes-version") && ps.contains("/api/v2/workspace"),
        "PowerShell smoke must send the required version header"
    );
}

#[test]
fn release_publishes_multi_arch_container_image_to_ghcr() {
    let release = read(".github/workflows/release.yml");
    assert!(
        release.contains("packages: write"),
        "release workflow must be allowed to publish container packages"
    );
    assert!(release.contains("ghcr.io"));
    assert!(release.contains("docker/login-action"));
    assert!(release.contains("docker/setup-qemu-action"));
    assert!(release.contains("docker/build-push-action"));
    assert!(release.contains("linux/amd64,linux/arm64"));
    assert!(release.contains("provenance: true") || release.contains("provenance=true"));
    assert!(release.contains("sbom: true") || release.contains("sbom=true"));
    let deployment = read("docs/operations/deployment.md");
    assert!(deployment.contains("ghcr.io/"));
    let production = read(".env.prod.example");
    assert!(production.contains("ion-of-notes"));
}

#[test]
fn development_compose_keeps_the_hardening_and_data_volume() {
    let compose = read("compose.yml");
    assert!(compose.contains("read_only: true"));
    assert!(compose.contains("cap_drop:"));
    assert!(compose.contains("no-new-privileges:true"));
    assert!(compose.contains("ion-data:/data"));
    assert!(compose.contains("ION_OF_NOTES_OWNER_PASSWORD_FILE"));
    assert!(compose.contains("healthcheck") || compose.contains("/health"));
}

#[test]
fn external_store_override_builds_the_matching_server_and_requires_both_urls() {
    let dockerfile = read("Dockerfile");
    let external = read("compose.external.yml");
    assert!(dockerfile.contains("ARG ION_SERVER_FEATURES="));
    assert!(dockerfile.contains("--features \"$ION_SERVER_FEATURES\""));
    assert!(external.contains("ION_SERVER_FEATURES: external"));
    assert!(
        external.contains("command: [\"--serve\", \"0.0.0.0:8787\"]"),
        "external compose must override the SQLite --database command"
    );
    let smoke = read("scripts/powershell/smoke-external.ps1");
    assert!(
        smoke.contains("--serve 0.0.0.0:8787"),
        "external smoke container must override the SQLite command"
    );
    for key in ["ION_OF_NOTES_POSTGRES_URL", "ION_OF_NOTES_REDIS_URL"] {
        assert!(external.contains(&format!("{key}: \"${{{key}:?")));
    }
    assert!(
        smoke.contains("--test multi_node_postgres"),
        "external smoke must run the production cluster adapter tests"
    );
}

#[test]
fn multi_node_rehearsal_script_covers_the_operational_matrix() {
    let script = read("scripts/powershell/smoke-multi-node.ps1");
    for required in [
        "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
        "ION_OF_NOTES_SHARED_CONTENT_DIR",
        "ION_OF_NOTES_NODE_ID=$nodeId",
        "missing-node-id",
        "missing-redis-url",
        "local-media",
        "cross-node-auth",
        "cross-node-pages",
        "authoritative-crdt-replacement",
        "bounded-media-range",
        "Backup-Cluster \"first\"",
        "backup-restore",
        "Backup-Cluster \"second\"",
        "second-backup-restart",
        "redis-outage",
        "node-restart",
        "malformed-event",
        "postgres-outage",
        "maintenance-recovery",
        "worker-recovery",
        "rolling-replacement",
        "prolonged-outage",
        "ION_OF_NOTES_CLUSTER_MAINTENANCE_INTERVAL_SECS=1",
        "MULTI-NODE SMOKE PASSED",
        "finally",
        "docker network rm",
        "summary.json",
    ] {
        assert!(
            script.contains(required),
            "multi-node rehearsal is missing {required}"
        );
    }
    let guide = read("docs/operations/multi-node.md");
    assert!(guide.contains("scripts/powershell/smoke-multi-node.ps1"));
    assert!(guide.contains("2026-12-21"));
}

#[test]
fn rolling_migration_rehearsal_script_covers_mixed_versions() {
    let script = read("scripts/powershell/smoke-rolling-migration.ps1");
    for required in [
        "PreviousRef = \"b3c920e\"",
        "git worktree add --detach",
        "Get-SourceSchemaVersion",
        "let latest = (\\d+)i32",
        "docker build",
        "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
        "Assert-SchemaVersion $previousSchemaVersion",
        "Assert-SchemaVersion $currentSchemaVersion",
        "size_bytes",
        "cluster_content_size_bytes",
        "mixed-version-old-write",
        "mixed-version-new-write",
        "mixed-version-content",
        "mixed-version-crdt",
        "legacy-pending-publication-recovery",
        "late-legacy-publication-recovery",
        "stage-b-schema-$currentSchemaVersion-upgrade",
        "stage-a-schema-$currentSchemaVersion-upgrade",
        "blocked-write-during-replacement",
        "old-image-rejects-schema-$currentSchemaVersion",
        "database schema version $currentSchemaVersion is newer than supported version $previousSchemaVersion",
        "cluster_event_publications",
        "rolling-legacy-publication",
        "rolling-late-publication",
        "schema_after = $currentSchemaVersion",
        "schema_after_media_id",
        "legacy_publication_id",
        "late_legacy_publication_sequence",
        "ROLLING MIGRATION SMOKE PASSED",
        "summary.json",
        "finally",
    ] {
        assert!(
            script.contains(required),
            "rolling migration rehearsal is missing {required}"
        );
    }
    for obsolete in [
        "Assert-SchemaVersion 8",
        "old-image-rejects-v7",
        "schema_after = 8",
        "v7_media_id",
        "database schema version 8 is newer",
    ] {
        assert!(
            !script.contains(obsolete),
            "rolling migration rehearsal retains obsolete label {obsolete}"
        );
    }
    let guide = read("docs/operations/multi-node.md");
    assert!(guide.contains("scripts/powershell/smoke-rolling-migration.ps1"));
    assert!(guide.contains("cross-version"));
}

#[test]
fn external_integration_gates_require_configured_services() {
    let ci = read(".github/workflows/ci.yml");
    for key in [
        "ION_OF_NOTES_REQUIRE_POSTGRES_TESTS: \"1\"",
        "ION_OF_NOTES_REQUIRE_REDIS_TESTS: \"1\"",
    ] {
        assert!(ci.contains(key), "CI adapter job must set {key}");
    }
    let smoke = read("scripts/powershell/smoke-external.ps1");
    for key in [
        "$env:ION_OF_NOTES_REQUIRE_POSTGRES_TESTS = \"1\"",
        "$env:ION_OF_NOTES_REQUIRE_REDIS_TESTS = \"1\"",
    ] {
        assert!(smoke.contains(key), "external smoke must set {key}");
    }
    let common = read("tests/common/mod.rs");
    for key in [
        "ION_OF_NOTES_REQUIRE_POSTGRES_TESTS",
        "ION_OF_NOTES_REQUIRE_REDIS_TESTS",
        "SKIPPED:",
    ] {
        assert!(
            common.contains(key),
            "integration gate helper missing {key}"
        );
    }
}

#[test]
fn production_compose_puts_caddy_in_front_and_keeps_the_app_private() {
    let compose = read("compose.prod.yml");
    assert!(compose.contains("caddy:"));
    assert!(compose.contains("443:443"));
    assert!(compose.contains("expose:"));
    assert!(compose.contains("8787"));
    assert!(compose.contains("depends_on:"));
    assert!(compose.contains("condition: service_healthy"));
    assert!(compose.contains("ION_OF_NOTES_TRUSTED_PROXIES"));
    assert!(compose.contains("ipv4_address: 172.30.0.2"));
    assert!(compose.contains("subnet: 172.30.0.0/24"));
    assert!(!compose.contains("ports:\n      - \"8787:8787\""));
}

#[test]
fn caddyfiles_proxy_the_app_and_use_tls() {
    let production = read("deploy/Caddyfile");
    assert!(production.contains("reverse_proxy ion-of-notes:8787"));
    assert!(production.contains("Strict-Transport-Security"));
    let local = read("deploy/Caddyfile.local");
    assert!(local.contains("tls internal"));
    assert!(local.contains("reverse_proxy ion-of-notes:8787"));
}

#[test]
fn build_profiles_and_desktop_feature_seam_stay_lean() {
    let cargo = read("Cargo.toml");
    assert!(cargo.contains("default = [\"desktop\"]"));
    assert!(cargo.contains("[profile.dev]"));
    assert!(cargo.contains("[profile.test]"));
    assert!(cargo.contains("debug = 0"));
    for test in ["ui", "fidelity", "ui_crdt", "screenshot"] {
        assert!(
            cargo.contains(&format!("name = \"{test}\"")),
            "missing desktop test target {test}"
        );
    }
}

#[test]
fn toolchain_and_update_automation_are_pinned() {
    let toolchain = read("rust-toolchain.toml");
    assert!(toolchain.contains("1.100.1"));
    assert!(toolchain.contains("rustfmt"));
    assert!(toolchain.contains("clippy"));
    assert!(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("renovate.json")
            .exists()
    );
}

#[test]
fn upstream_dependencies_track_their_advisory_exceptions() {
    let cargo = read("Cargo.toml");
    assert!(cargo.contains("yrs = \"0.28.2\""));
    assert!(!cargo.contains("vendor/yrs"));
    assert!(!cargo.contains("nexaccess"));
    assert!(!cargo.contains("[patch.crates-io]"));
    let audit = read(".cargo/audit.toml");
    for id in [
        "RUSTSEC-2026-0215",
        "RUSTSEC-2026-0370",
        "RUSTSEC-2026-0371",
        "RUSTSEC-2026-0372",
    ] {
        assert!(audit.contains(id), "missing audit exception {id}");
    }
    assert!(audit.contains("y-crdt/y-crdt/issues/755"));
    assert!(audit.contains("AccessKit/accesskit/issues/881"));
    let dockerfile = read("Dockerfile");
    assert!(!dockerfile.contains("vendor/yrs"));
    let gitlab = read(".gitlab-ci.yml");
    assert!(!gitlab.contains("vendor/yrs"));
    assert!(!gitlab.contains("vendor/nexaccess-notices"));
    let release = read(".github/workflows/release.yml");
    assert!(!release.contains("vendor/yrs"));
    assert!(
        !std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("vendor/nexaccess-notices")
            .exists()
    );
}

#[test]
fn performance_workflow_is_scheduled_and_compares_matching_image_baseline() {
    let workflow = read(".github/workflows/performance.yml");
    assert!(workflow.contains("schedule:"));
    assert!(workflow.contains("workflow_dispatch:"));
    assert!(workflow.contains("refresh_baseline:"));
    assert!(!workflow.contains("pull_request:"));
    assert!(workflow.contains("runs-on: ubuntu-24.04"));
    assert!(workflow.contains("ION_OF_NOTES_BENCH: \"1\""));
    assert!(workflow.contains("--release"));
    assert!(workflow.contains("actions/upload-artifact@"));
    assert!(workflow.contains("actions/cache/restore@"));
    assert!(workflow.contains("actions/cache/save@"));
    assert!(workflow.contains("benchmark-baseline-ubuntu-24.04-x64-"));
    assert!(workflow.contains("ION_OF_NOTES_BENCH_BOOTSTRAP: \"1\""));
    assert!(workflow.contains("ION_OF_NOTES_BENCH_MAX_BYTES_REGRESSION"));
    assert!(workflow.contains("--test bench_compare"));
    assert!(!workflow.contains("perf/baseline.json"));
    let baseline = read("perf/baseline.json");
    assert!(baseline.contains("\"schema\""));
    assert!(baseline.contains("\"commit\""));
    assert!(!baseline.contains("\"commit\": \"local\""));
    for field in ["\"os\"", "\"profile\"", "\"cpu\"", "\"threads\""] {
        assert!(baseline.contains(field), "baseline missing {field}");
    }
    let report = read("tests/bench_report.rs");
    assert!(report.contains("GITHUB_SHA"));
}

#[test]
fn release_workflow_publishes_checksums_after_both_platforms() {
    let workflow = read(".github/workflows/release.yml");
    assert!(workflow.contains("tags:"));
    assert!(workflow.contains("vendor/dictionaries"));
    assert!(workflow.contains("needs: [linux-server, windows]"));
    assert!(workflow.contains("sha256sum"));
    assert!(workflow.contains("SHA256SUMS"));
    assert!(workflow.contains("gh release upload"));
    assert!(workflow.contains("--generate-notes"));
}

#[test]
fn release_publishers_wait_for_the_cross_session_assurance_matrix() {
    let workflow = read(".github/workflows/release.yml");
    let workflow = workflow.lines().collect::<Vec<_>>().join("\n");
    let jobs = workflow.split_once("jobs:\n").unwrap().1;
    let job = |name: &str| {
        let start = format!("  {name}:\n");
        jobs.split_once(&start)
            .unwrap_or_else(|| panic!("missing release job {name}"))
            .1
            .lines()
            .take_while(|line| line.is_empty() || line.starts_with("    "))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let assurance = job("release-assurance");
    for runner in ["ubuntu-latest", "windows-latest"] {
        assert!(assurance.contains(runner), "assurance missing {runner}");
    }
    let step = |platform: &str| {
        assurance
            .split(&format!("if: runner.os == '{platform}'"))
            .nth(1)
            .unwrap_or_else(|| panic!("missing {platform} assurance step"))
            .split("- name:")
            .next()
            .unwrap()
            .to_string()
    };
    let linux = step("Linux");
    for target in [
        "--no-default-features",
        "--test deployment",
        "--test auth",
        "--test authorization",
        "--test persistence",
        "--test remote",
    ] {
        assert!(linux.contains(target), "Linux assurance missing {target}");
    }
    let windows = step("Windows");
    for target in [
        "--test app",
        "--test remote",
        "--test ui",
        "--test visual_matrix",
    ] {
        assert!(
            windows.contains(target),
            "Windows assurance missing {target}"
        );
    }
    assert!(assurance.contains("scripts/powershell/smoke-server.ps1"));
    let remote_test = read("tests/remote.rs");
    assert!(
        remote_test.contains("#[cfg(unix)]\n#[test]\nfn saved_session_is_private_on_unix()")
            || remote_test
                .contains("#[cfg(unix)]\r\n#[test]\r\nfn saved_session_is_private_on_unix()"),
        "Unix session permission test is missing"
    );
    assert!(
        remote_test.contains("#[cfg(windows)]")
            && remote_test.contains("fn saved_session_is_private_on_windows()"),
        "Windows session ACL test is missing"
    );
    for publisher in ["linux-server", "windows"] {
        assert!(
            job(publisher).contains("needs: release-assurance"),
            "{publisher} can publish without assurance"
        );
    }
}

#[test]
fn default_build_and_all_server_consumers_select_runtime() {
    let docker = read("Dockerfile");
    let runtime = docker.rsplit("\nFROM ").next().unwrap();
    assert!(
        runtime.contains("AS runtime") && runtime.contains("ENTRYPOINT [\"ion-of-notes-server\"]")
    );
    for path in [
        "compose.yml",
        "compose.prod.yml",
        ".github/workflows/release.yml",
    ] {
        assert!(read(path).contains("target: runtime"), "{path}");
    }
    assert!(read("docker-bake.hcl").contains("target     = \"runtime\""));
}

#[test]
fn recovery_rehearsal_exercises_real_services() {
    assert!(read("scripts/bash/smoke-images.sh").contains("ION_OF_NOTES_OWNER_PASSWORD="));
    let smoke = read("scripts/bash/smoke-recovery.sh");
    for cmd in [
        "sftp.command",
        "backup-postgres.sh",
        "restore-postgres.sh",
        "psql",
        "restic init",
    ] {
        assert!(smoke.contains(cmd), "{cmd}");
    }
}
