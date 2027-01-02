#!/usr/bin/env python3
"""Bind physical/operational validation evidence to exact package bytes (spec 0834).

Layout produced by ``bind``:

    evidence/<source_commit>/<artifact_sha256>/
      manifest.json      package manifest snapshot
      runtime.json       host/device/toolchain/runtime identity
      summary.json       combined evidence summaries and component hashes
      logs/              preserved logs and screen evidence
      checksums.txt      SHA-256 of every evidence file

``verify`` checks the bundle checksums and explicitly reports which package
components have matching physical/operational validation bytes.
"""

from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import re
import shutil
import sys
import uuid
from pathlib import Path

HEX64 = re.compile(r"^[0-9a-f]{64}$")


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def load_json(path: Path) -> dict:
    return json.loads(path.read_text())


def artifact_by_kind(manifest: dict, kind: str, name_suffix: str = "") -> dict | None:
    for artifact in manifest.get("artifacts", []):
        if artifact.get("kind") != kind:
            continue
        if name_suffix and not artifact.get("path", "").endswith(name_suffix):
            continue
        return artifact
    return None


def component(
    name: str,
    validation: str,
    observed_sha256: str | None,
    package_artifact: dict | None,
    source_summary: str,
) -> dict:
    expected = package_artifact.get("sha256") if package_artifact else None
    matched = None if expected is None else (expected == observed_sha256)
    return {
        "component": name,
        "validation": validation,
        "observed_sha256": observed_sha256,
        "package_artifact": package_artifact.get("path") if package_artifact else None,
        "expected_sha256": expected,
        "match": matched,
        "source": source_summary,
    }


def build_components(manifest: dict, physical: dict | None, operational: dict | None) -> list[dict]:
    components: list[dict] = []
    if physical:
        apk = artifact_by_kind(manifest, "client", ".apk")
        components.append(
            component(
                "android-client-apk",
                "physical",
                physical.get("apk_sha256"),
                apk,
                "physical summary",
            )
        )
    if operational:
        server = artifact_by_kind(manifest, "server")
        if manifest.get("platform") == "linux":
            # On a Linux package the packaged server is the Linux executable.
            pass
        components.append(
            component(
                "android-server-node",
                "operational",
                operational.get("android_binary_sha256"),
                server if manifest.get("platform") != "linux" else None,
                "operational summary",
            )
        )
        if manifest.get("platform") == "linux":
            components.append(
                component(
                    "linux-server-node",
                    "operational",
                    operational.get("linux_binary_sha256"),
                    server,
                    "operational summary",
                )
            )
        else:
            components.append(
                component(
                    "linux-server-node",
                    "operational",
                    operational.get("linux_binary_sha256"),
                    None,
                    "operational summary (external x86_64 node binary, not in this package)",
                )
            )
    return components


def copy_if_file(source: Path, destination_dir: Path, prefix: str, copied: list[Path]) -> None:
    try:
        if not source.is_file():
            return
        destination_dir.mkdir(parents=True, exist_ok=True)
        target = destination_dir / f"{prefix}-{source.name}"
        shutil.copy2(source, target)
        copied.append(target)
    except OSError:
        pass


def clean_text_lines(text: str) -> str:
    """Strip trailing whitespace and blank-only trailing lines for public logs."""
    lines = [line.rstrip() for line in text.splitlines()]
    while lines and not lines[-1]:
        lines.pop()
    return "\n".join(lines) + ("\n" if lines else "")


def sanitize_application_log(source: Path, destination: Path) -> bool:
    try:
        if not source.is_file():
            return False
        kept = []
        for line in source.read_text(errors="replace").splitlines():
            clean = line.rstrip()
            lower = clean.lower()
            if any(
                token in lower
                for token in (
                    "ionofnotes",
                    "ion_of_notes",
                    "ion-of-notes",
                    "com.ionofnotes.app",
                )
            ):
                kept.append(clean)
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(("\n".join(kept) + "\n") if kept else "")
        return True
    except OSError:
        return False


def sanitize_physical_summary(summary: dict) -> dict:
    public = dict(summary)
    for key in ("serial", "apk", "pid"):
        public.pop(key, None)
    public["device_serial"] = None
    evidence = summary.get("evidence") or {}
    public["evidence"] = {
        key: Path(value).name
        for key, value in evidence.items()
        if isinstance(value, str)
        and key not in {"devices", "logcat"}
    }
    protocol = summary.get("protocol_evidence") or {}
    public["protocol_evidence"] = {
        key: Path(value).name for key, value in protocol.items() if isinstance(value, str)
    }
    return public


def sanitize_operational_summary(summary: dict) -> dict:
    public = dict(summary)
    for key in ("linux_binary", "android_binary", "linux_node_port", "android_node_forwarded_port"):
        public.pop(key, None)
    # Keep the sandbox/test port numbers out of the public record; hashes,
    # scenarios and status remain.
    for key in ("postgres_port", "redis_port"):
        public.pop(key, None)
    logs = summary.get("logs") or {}
    public["logs"] = {
        "linux_runs": [Path(path).name for path in logs.get("linux_runs", [])],
        "android_runs": [Path(path).name for path in logs.get("android_runs", [])],
    }
    return public


EVIDENCE_PROTOCOL = {"name": "ion-evidence", "version": 1}
REQUIRED_PHYSICAL_CHECKS = (
    "clean_install",
    "first_frame_rendered",
    "process_alive",
    "logcat_clean",
    "background_resume",
    "rotation_survived",
    "force_stop_relaunch",
)
REQUIRED_OPERATIONAL_SCENARIOS = (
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
)


def validate_physical_summary(summary: dict) -> list[str]:
    failures = []
    if summary.get("status") != "physical-smoke-captured":
        failures.append(
            f"physical status is {summary.get('status')!r}, expected 'physical-smoke-captured'"
        )
    if summary.get("protocol_automated") is not True:
        failures.append("physical lifecycle protocol is not marked automated/complete")
    checks = summary.get("checks") or {}
    for name in REQUIRED_PHYSICAL_CHECKS:
        if checks.get(name) is not True:
            failures.append(f"physical required check {name} is missing or not true")
    apk_hash = summary.get("apk_sha256")
    if not isinstance(apk_hash, str) or not HEX64.fullmatch(apk_hash.lower()):
        failures.append("physical apk_sha256 is missing or invalid")
    return failures


def validate_operational_summary(summary: dict) -> list[str]:
    failures = []
    if summary.get("status") != "passed":
        failures.append(f"operational status is {summary.get('status')!r}, expected 'passed'")
    for key in ("android_binary_sha256", "linux_binary_sha256"):
        value = summary.get(key)
        if not isinstance(value, str) or not HEX64.fullmatch(value.lower()):
            failures.append(f"operational {key} is missing or invalid")
    scenarios = summary.get("scenarios") or {}
    for name in REQUIRED_OPERATIONAL_SCENARIOS:
        value = scenarios.get(name)
        if not isinstance(value, str) or not value.strip():
            failures.append(f"operational required scenario {name} is missing")
        elif "failed" in value.lower():
            failures.append(f"operational scenario {name} reports failure: {value}")
    return failures


def validate_summaries(physical: dict | None, operational: dict | None) -> list[str]:
    failures = []
    if physical is not None:
        failures.extend(validate_physical_summary(physical))
    if operational is not None:
        failures.extend(validate_operational_summary(operational))
    return failures


def bind(args: argparse.Namespace) -> int:
    package = Path(args.package).resolve()
    manifest = load_json(package / "manifest.json")
    if not args.allow_dirty and manifest.get("source_dirty"):
        print("FAIL: package manifest records a dirty source tree", file=sys.stderr)
        return 1
    commit = manifest.get("source_commit", "")
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        print(f"FAIL: package manifest has invalid source_commit {commit!r}", file=sys.stderr)
        return 1
    key = manifest.get("tested_artifact_sha256")
    if not key or not HEX64.fullmatch(key):
        apk = artifact_by_kind(manifest, "client", ".apk")
        server = artifact_by_kind(manifest, "server")
        key = (apk or server or {}).get("sha256")
    if not key or not HEX64.fullmatch(key):
        print("FAIL: cannot determine package artifact identity", file=sys.stderr)
        return 1
    physical_raw = load_json(Path(args.physical)) if args.physical else None
    operational_raw = load_json(Path(args.operational)) if args.operational else None
    if physical_raw is None and operational_raw is None:
        print("FAIL: at least one physical or operational summary is required", file=sys.stderr)
        return 1
    validation_failures = validate_summaries(physical_raw, operational_raw)
    if validation_failures:
        for failure in validation_failures:
            print(f"FAIL: {failure}", file=sys.stderr)
        return 1
    physical = sanitize_physical_summary(physical_raw) if physical_raw else None
    operational = sanitize_operational_summary(operational_raw) if operational_raw else None
    components = build_components(manifest, physical, operational)
    mismatches = [item for item in components if item["match"] is False]
    if mismatches:
        for item in mismatches:
            print(
                f"FAIL: validated component {item['component']} hash {item['observed_sha256']} "
                f"does not match package artifact {item['package_artifact']} "
                f"({item['expected_sha256']})",
                file=sys.stderr,
            )
        return 1
    artifact_root = Path(args.out) / commit / key
    artifact_root.mkdir(parents=True, exist_ok=True)
    run_id = (
        args.run_id.strip()
        if getattr(args, "run_id", None) and args.run_id.strip()
        else "run-"
        + datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%S%f")
        + "-"
        + uuid.uuid4().hex[:8]
    )
    if not re.fullmatch(r"[A-Za-z0-9._-]+", run_id):
        print("FAIL: evidence run id contains unsafe characters", file=sys.stderr)
        return 1
    destination = artifact_root / run_id
    if destination.exists():
        print(f"FAIL: evidence run already exists: {destination}", file=sys.stderr)
        return 1
    staging = artifact_root / f".stage-{run_id}-{uuid.uuid4().hex[:8]}"
    staging.mkdir(parents=True, exist_ok=False)
    try:
        return _bind_stage(
            args,
            package,
            manifest,
            commit,
            key,
            physical_raw,
            operational_raw,
            physical,
            operational,
            components,
            staging,
            destination,
            run_id,
        )
    except BaseException:
        shutil.rmtree(staging, ignore_errors=True)
        raise


def _bind_stage(
    args: argparse.Namespace,
    package: Path,
    manifest: dict,
    commit: str,
    key: str,
    physical_raw: dict | None,
    operational_raw: dict | None,
    physical: dict | None,
    operational: dict | None,
    components: list[dict],
    staging: Path,
    destination: Path,
    run_id: str,
) -> int:
    shutil.copy2(package / "manifest.json", staging / "manifest.json")
    logs_dir = staging / "logs"
    copied: list[Path] = []
    if physical_raw:
        raw_evidence = physical_raw.get("evidence") or {}
        app_log = raw_evidence.get("application_log") or raw_evidence.get("logcat")
        if isinstance(app_log, str):
            logs_dir.mkdir(parents=True, exist_ok=True)
            target = logs_dir / "physical-application-log.txt"
            if sanitize_application_log(Path(app_log), target):
                copied.append(target)
        for key_name, path_value in raw_evidence.items():
            if not isinstance(path_value, str) or key_name in {"devices", "logcat", "application_log"}:
                continue
            copy_if_file(Path(path_value), logs_dir, "physical", copied)
        for path_value in (physical_raw.get("protocol_evidence") or {}).values():
            if isinstance(path_value, str):
                copy_if_file(Path(path_value), logs_dir, "physical-protocol", copied)
    if operational_raw:
        raw_logs = operational_raw.get("logs") or {}
        for path_value in raw_logs.get("linux_runs", []):
            copy_if_file(Path(path_value), logs_dir, "linux", copied)
        for path_value in raw_logs.get("android_runs", []):
            copy_if_file(Path(path_value), logs_dir, "android", copied)
        for field in ("linux", "android"):
            path_value = raw_logs.get(field)
            if isinstance(path_value, str):
                copy_if_file(Path(path_value), logs_dir, field, copied)
    # Normalize copied text logs to avoid trailing whitespace in public evidence.
    for path in copied:
        if path.suffix in {".log", ".txt"} and path.is_file():
            try:
                path.write_text(clean_text_lines(path.read_text(errors="replace")))
            except OSError:
                pass
    runtime = {
        "recorded_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "source_commit": commit,
        "artifact_key": key,
        "run_id": run_id,
        "platform": manifest.get("platform"),
        "target": manifest.get("target"),
        "profile": manifest.get("profile"),
        "toolchain": manifest.get("toolchain"),
        "features": manifest.get("features"),
        "source_dirty": manifest.get("source_dirty"),
        "physical": {
            "device_serial": (physical or {}).get("device_serial")
            or (physical or {}).get("serial"),
            "device_model": (physical or {}).get("device_model")
            or (physical or {}).get("model"),
            "android_api": (physical or {}).get("android_api"),
            "status": (physical or {}).get("status"),
            "checks": (physical or {}).get("checks"),
        },
        "operational": {
            "host_os": (operational or {}).get("host_os"),
            "device_serial": (operational or {}).get("device_serial"),
            "device_model": (operational or {}).get("device_model"),
            "android_api": (operational or {}).get("android_api"),
            "status": (operational or {}).get("status"),
            "scenarios": (operational or {}).get("scenarios"),
        },
    }
    for item in components:
        item["protocol"] = dict(EVIDENCE_PROTOCOL)
    summary = {
        "source_commit": commit,
        "artifact_key": key,
        "run_id": run_id,
        "evidence_protocol": dict(EVIDENCE_PROTOCOL),
        "components": components,
        "physical": physical,
        "operational": operational,
    }
    (staging / "runtime.json").write_text(json.dumps(runtime, indent=2) + "\n")
    (staging / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    checksums = []
    for path in sorted(staging.rglob("*")):
        if path.is_file() and path.name != "checksums.txt":
            checksums.append(f"{sha256_file(path)}  {path.relative_to(staging).as_posix()}")
    (staging / "checksums.txt").write_text("\n".join(checksums) + "\n")
    # Publish the complete run directory atomically; existing runs are kept.
    staging.rename(destination)
    print(f"evidence bound: {destination}")
    for item in components:
        state = (
            "matches package"
            if item["match"]
            else "external/not in package"
            if item["match"] is None
            else "MISMATCH"
        )
        print(
            f"component: {item['component']} {item['validation']} sha256={item['observed_sha256']} ({state})"
        )
    return 0


def verify_bundle(evidence: Path, package: Path | None = None, report: bool = True) -> list[dict]:
    evidence = evidence.resolve()
    summary_path = evidence / "summary.json"
    if not summary_path.is_file():
        raise SystemExit(f"FAIL: evidence summary missing: {summary_path}")
    summary = load_json(summary_path)
    failures = []
    expected_files = {}
    checksums_path = evidence / "checksums.txt"
    if not checksums_path.is_file():
        failures.append("checksums.txt missing")
    else:
        for line in checksums_path.read_text().splitlines():
            if not line.strip():
                continue
            digest, rel = line.split("  ", 1)
            expected_files[rel] = digest
    actual_files = {
        path.relative_to(evidence).as_posix(): sha256_file(path)
        for path in evidence.rglob("*")
        if path.is_file() and path.name != "checksums.txt"
    }
    for rel, digest in expected_files.items():
        if actual_files.get(rel) != digest:
            failures.append(f"evidence checksum mismatch: {rel}")
    for rel in actual_files:
        if rel not in expected_files:
            failures.append(f"unlisted evidence file: {rel}")
    protocol = summary.get("evidence_protocol") or {}
    if protocol.get("name") != EVIDENCE_PROTOCOL["name"] or protocol.get("version") != EVIDENCE_PROTOCOL["version"]:
        failures.append(f"unsupported or missing evidence protocol: {protocol!r}")
    validation_failures = validate_summaries(
        summary.get("physical"), summary.get("operational")
    )
    failures.extend(validation_failures)
    manifest = load_json(evidence / "manifest.json")
    package_manifest_data = manifest
    if package is not None:
        package_manifest_data = load_json(Path(package).resolve() / "manifest.json")
        if package_manifest_data != manifest:
            failures.append("evidence package manifest differs from current package manifest")
    artifacts = {item["path"]: item for item in package_manifest_data.get("artifacts", [])}
    components = summary.get("components", [])
    for item in components:
        path = item.get("package_artifact")
        if not item.get("match"):
            if item.get("match") is False:
                failures.append(f"component hash mismatch: {item.get('component')}")
            continue
        artifact = artifacts.get(path)
        if artifact is None:
            failures.append(f"component package artifact missing: {path}")
            continue
        if (
            artifact.get("sha256") != item.get("observed_sha256")
            or artifact.get("sha256") != item.get("expected_sha256")
        ):
            failures.append(f"component package hash mismatch: {item.get('component')}")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}", file=sys.stderr)
        raise SystemExit(1)
    if report:
        print(f"evidence verified: {evidence}")
        for item in components:
            if item.get("match"):
                print(
                    f"validated component: {item['component']} ({item['validation']}) "
                    f"sha256={item['observed_sha256']} matches package {item['package_artifact']}"
                )
            else:
                print(
                    f"observed runtime component: {item['component']} ({item['validation']}) "
                    f"sha256={item.get('observed_sha256')} not packaged"
                )
    return components


def main() -> int:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="command", required=True)
    bind_parser = sub.add_parser("bind")
    bind_parser.add_argument("--package", required=True)
    bind_parser.add_argument("--physical", default=None)
    bind_parser.add_argument("--operational", default=None)
    bind_parser.add_argument("--out", default="evidence")
    bind_parser.add_argument("--allow-dirty", action="store_true")
    bind_parser.add_argument("--run-id", default=None)
    verify_parser = sub.add_parser("verify")
    verify_parser.add_argument("--evidence", required=True)
    verify_parser.add_argument("--package", default=None)
    args = parser.parse_args()
    if args.command == "bind":
        return bind(args)
    verify_bundle(Path(args.evidence), Path(args.package) if args.package else None)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
