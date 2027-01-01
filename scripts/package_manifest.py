#!/usr/bin/env python3
"""Write or verify package manifests and SHA256SUMS (specs 0685, 0686)."""

import argparse
import datetime
import hashlib
import json
import re
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def git_value(root: Path, *args: str) -> str:
    try:
        result = subprocess.run(
            ["git", *args], cwd=root, capture_output=True, text=True, check=True
        )
        return result.stdout.strip()
    except Exception:
        return "unknown"


def artifact_kind(platform: str, rel: str) -> str:
    name = rel.rsplit("/", 1)[-1]
    if name.endswith(".apk"):
        return "client"
    if name == "ion-of-notes-server" or name == "ion-of-notes-server.exe":
        return "server"
    if platform == "linux" and name.endswith(".tar") and "docker" in name:
        return "server-docker"
    if rel in {"bin/ion-of-notes", "bin/ion-of-notes.exe"}:
        return "client"
    return "support"


def default_tested_artifact_path(platform: str) -> str:
    return {
        "android": "ion-of-notes.apk",
        "linux": "bin/ion-of-notes",
        "windows": "bin/ion-of-notes.exe",
    }.get(platform, "")


def valid_sha256(value: str) -> bool:
    return bool(re.fullmatch(r"[0-9a-fA-F]{64}", value))


def write_manifest(args: argparse.Namespace) -> None:
    out = Path(args.out)
    root = Path(args.root).resolve()
    artifacts = []
    for path in sorted(out.rglob("*")):
        if not path.is_file() or path.name in {"manifest.json", "SHA256SUMS"}:
            continue
        rel = path.relative_to(out).as_posix()
        artifacts.append(
            {
                "name": path.name,
                "path": rel,
                "kind": artifact_kind(args.platform, rel),
                "size_bytes": path.stat().st_size,
                "sha256": sha256_file(path),
            }
        )
    tested_hash = (args.tested_sha256 or "").strip() or None
    tested_path = (args.tested_artifact or "").strip() or None
    if tested_hash is not None:
        if not valid_sha256(tested_hash):
            raise SystemExit("FAIL: tested_artifact_sha256 must be a 64-character hex digest")
        if tested_path is None:
            tested_path = default_tested_artifact_path(args.platform)
        if not tested_path:
            raise SystemExit("FAIL: tested artifact path is required for this platform")
    elif tested_path is not None:
        raise SystemExit("FAIL: tested_artifact_path requires tested_artifact_sha256")
    commit = git_value(root, "rev-parse", "HEAD")
    status = git_value(root, "status", "--porcelain")
    manifest = {
        "platform": args.platform,
        "target": args.target,
        "profile": args.profile,
        "version": args.version,
        "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "source_commit": commit,
        "source_dirty": bool(status and status != "unknown"),
        "toolchain": subprocess.run(
            ["rustc", "--version"], capture_output=True, text=True
        ).stdout.strip(),
        "features": args.features,
        "server_mode": args.server_mode,
        "abi": args.abi,
        "tested_artifact_sha256": tested_hash,
        "tested_artifact_path": tested_path,
        "install": args.install or None,
        "artifacts": artifacts,
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    lines = []
    for path in sorted(out.rglob("*")):
        if path.is_file() and path.name != "SHA256SUMS":
            lines.append(
                f"{sha256_file(path)}  {path.relative_to(out).as_posix()}"
            )
    (out / "SHA256SUMS").write_text("\n".join(lines) + "\n")


def read_manifest(out: Path) -> dict:
    return json.loads((out / "manifest.json").read_text())


def verify(out: Path, archive: Path | None, evidence: Path | None = None) -> None:
    display = out
    out = out.resolve()
    manifest = read_manifest(out)
    artifacts = {item["path"]: item for item in manifest["artifacts"]}
    failures = []
    for path in sorted(out.rglob("*")):
        if not path.is_file() or path.name in {"manifest.json", "SHA256SUMS"}:
            continue
        rel = path.relative_to(out).as_posix()
        item = artifacts.get(rel)
        if item is None:
            failures.append(f"unlisted file: {rel}")
            continue
        actual = sha256_file(path)
        if actual != item["sha256"] or path.stat().st_size != item["size_bytes"]:
            failures.append(f"manifest mismatch: {rel}")
    for rel, item in artifacts.items():
        if not (out / rel).is_file():
            failures.append(f"missing artifact: {rel}")
    tested_hash = manifest.get("tested_artifact_sha256")
    tested_path = manifest.get("tested_artifact_path")
    if tested_hash is not None:
        if not isinstance(tested_hash, str) or not valid_sha256(tested_hash):
            failures.append("tested_artifact_sha256 must be a 64-character hex digest")
        else:
            if not tested_path:
                tested_path = default_tested_artifact_path(manifest.get("platform", ""))
            if not tested_path or tested_path not in artifacts:
                failures.append(f"tested artifact is not listed: {tested_path}")
            elif (out / tested_path).is_file():
                actual = sha256_file(out / tested_path)
                if actual != tested_hash.lower():
                    failures.append(
                        f"tested artifact hash mismatch: {tested_path} "
                        f"declared {tested_hash.lower()} actual {actual}"
                    )
    elif tested_path:
        failures.append("tested_artifact_path requires tested_artifact_sha256")
    sums = {}
    for line in (out / "SHA256SUMS").read_text().splitlines():
        if not line.strip():
            continue
        digest, rel = line.split("  ", 1)
        sums[rel] = digest
    for path in sorted(out.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(out).as_posix()
        if rel == "SHA256SUMS":
            continue
        if sums.get(rel) != sha256_file(path):
            failures.append(f"SHA256SUMS mismatch: {rel}")
    if set(sums) != {
        p.relative_to(out).as_posix() for p in out.rglob("*") if p.is_file()
    } - {"SHA256SUMS"}:
        failures.append("SHA256SUMS does not list the exact package file set")
    if archive is not None:
        members = {}
        if ".zip" in archive.name:
            with zipfile.ZipFile(archive) as zf:
                for info in zf.infolist():
                    if info.is_dir():
                        continue
                    rel = info.filename.lstrip("./")
                    members[rel] = hashlib.sha256(zf.read(info)).hexdigest()
        elif ".tar.gz" in archive.name or ".tgz" in archive.name:
            with tarfile.open(archive, "r:gz") as tf:
                for member in tf.getmembers():
                    if not member.isfile():
                        continue
                    rel = member.name.lstrip("./")
                    handle = tf.extractfile(member)
                    assert handle is not None
                    members[rel] = hashlib.sha256(handle.read()).hexdigest()
        else:
            failures.append(f"unsupported archive: {archive}")
        disk = {
            p.relative_to(out).as_posix(): sha256_file(p)
            for p in out.rglob("*")
            if p.is_file()
        }
        if members != disk:
            failures.append("archive contents differ from package directory")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}", file=sys.stderr)
        raise SystemExit(1)
    print(f"package verified: {display} ({len(artifacts)} artifacts)")
    if archive is not None:
        print(f"archive verified: {archive}")
    if evidence is not None:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import evidence_bundle  # noqa: E402

        components = evidence_bundle.verify_bundle(evidence, out, report=True)
        matched = [item["component"] for item in components if item.get("match")]
        if matched:
            print("validated packaged components: " + ", ".join(matched))


def main() -> None:
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="command", required=True)
    write = sub.add_parser("write")
    write.add_argument("--out", required=True)
    write.add_argument("--root", default=".")
    write.add_argument("--platform", required=True)
    write.add_argument("--version", required=True)
    write.add_argument("--profile", required=True)
    write.add_argument("--target", required=True)
    write.add_argument("--features", default="")
    write.add_argument("--server-mode", default=None)
    write.add_argument("--abi", default=None)
    write.add_argument("--tested-sha256", default=None)
    write.add_argument("--tested-artifact", default=None)
    write.add_argument("--install", default=None)
    verify_parser = sub.add_parser("verify")
    verify_parser.add_argument("--out", required=True)
    verify_parser.add_argument("--archive", default=None)
    verify_parser.add_argument("--evidence", default=None)
    zip_parser = sub.add_parser("archive-zip")
    zip_parser.add_argument("--out", required=True)
    zip_parser.add_argument("--archive", required=True)
    args = parser.parse_args()
    if args.command == "write":
        write_manifest(args)
    elif args.command == "archive-zip":
        stage, archive = Path(args.out), Path(args.archive)
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zf:
            for path in sorted(stage.rglob("*")):
                if path.is_file():
                    zf.write(path, path.relative_to(stage).as_posix())
    else:
        verify(
            Path(args.out),
            Path(args.archive) if args.archive else None,
            Path(args.evidence) if args.evidence else None,
        )


if __name__ == "__main__":
    main()
