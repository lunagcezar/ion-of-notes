#!/usr/bin/env python3
"""Publish a verified package/archive pair through one atomic generation pointer.

Specs 0685/0704: staging and verification happen before publication. On POSIX
the package directory and archive are stable symlinks through a single
`current` generation symlink; swapping `current` is the last publication step,
so an interruption leaves either the previous complete distribution or the new
complete distribution, never a mixed pair. Other platforms use a backup and
rollback publication with the same staged verification.
"""

import argparse
import datetime
import hashlib
import os
import shutil
import sys
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import package_manifest  # noqa: E402


def safe_name(value: str) -> str:
    cleaned = "".join(ch if ch.isalnum() or ch in "._-" else "_" for ch in value)
    return cleaned or "package"


def release_root_for(out: Path, archive: Path) -> Path:
    digest = hashlib.sha256(f"{out}|{archive}".encode()).hexdigest()[:12]
    return archive.parent / ".ion-releases" / f"{safe_name(out.name)}-{digest}"


def relative_target(target: Path, link: Path) -> str:
    return os.path.relpath(target, start=link.parent)


def replace_symlink(link: Path, target: Path) -> None:
    link.parent.mkdir(parents=True, exist_ok=True)
    temp = link.parent / f".{link.name}.tmp.{os.getpid()}.{uuid.uuid4().hex[:8]}"
    if temp.exists() or temp.is_symlink():
        temp.unlink()
    os.symlink(relative_target(target, link), temp)
    try:
        os.replace(temp, link)
    except BaseException:
        try:
            temp.unlink()
        except FileNotFoundError:
            pass
        raise


def migrate_legacy(out: Path, archive: Path, root: Path) -> Path | None:
    """Move an older real distribution into a generation and point stable paths at it."""
    if not out.exists() and not archive.exists():
        return None
    if out.is_symlink() and archive.is_symlink():
        try:
            out_target = out.resolve(strict=False)
            archive_target = archive.resolve(strict=False)
            if root in out_target.parents and root in archive_target.parents:
                return None
        except OSError:
            pass
    legacy = root / f"legacy-{datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S%f')}-{os.getpid()}"
    legacy.mkdir(parents=True, exist_ok=False)
    if out.exists() or out.is_symlink():
        shutil.move(str(out), str(legacy / "package"))
    if archive.exists() or archive.is_symlink():
        shutil.move(str(archive), str(legacy / archive.name))
    current = root / "current"
    if current.is_symlink() or current.exists():
        if current.is_symlink() or current.is_file():
            current.unlink()
        else:
            shutil.rmtree(current)
    os.symlink(legacy.name, current)
    replace_symlink(out, current / "package")
    replace_symlink(archive, current / archive.name)
    return legacy


def publish_posix(package: Path, archive_temp: Path, out: Path, archive: Path) -> None:
    root = release_root_for(out, archive)
    root.mkdir(parents=True, exist_ok=True)
    migrate_legacy(out, archive, root)
    generation_name = (
        f"gen-{datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S%f')}"
        f"-{os.getpid()}-{uuid.uuid4().hex[:8]}"
    )
    generation = root / generation_name
    generation.mkdir(parents=True, exist_ok=False)
    published_package = generation / "package"
    published_archive = generation / archive.name
    current = root / "current"
    try:
        shutil.move(str(package), str(published_package))
        shutil.move(str(archive_temp), str(published_archive))
        package_manifest.verify(published_package, published_archive)
        # Stable paths already route through `current`; swapping this one
        # symlink switches package and archive together.
        replace_symlink(out, current / "package")
        replace_symlink(archive, current / archive.name)
        temp_current = root / f".current.tmp.{os.getpid()}.{uuid.uuid4().hex[:8]}"
        os.symlink(generation_name, temp_current)
        try:
            os.replace(temp_current, current)
        except BaseException:
            try:
                temp_current.unlink()
            except FileNotFoundError:
                pass
            raise
    except BaseException:
        if generation.exists():
            shutil.rmtree(generation, ignore_errors=True)
        raise
    keep = {current.resolve().name}
    generations = sorted(
        (path for path in root.iterdir() if path.is_dir() and path.name.startswith(("gen-", "legacy-"))),
        key=lambda path: path.name,
        reverse=True,
    )
    for path in generations[3:]:
        if path.name not in keep:
            shutil.rmtree(path, ignore_errors=True)


def publish_fallback(package: Path, archive_temp: Path, out: Path, archive: Path) -> None:
    """Backup/rollback publication for platforms without reliable symlinks."""
    token = f"{os.getpid()}.{uuid.uuid4().hex[:8]}"
    out_backup = out.with_name(f".{out.name}.backup.{token}")
    archive_backup = archive.with_name(f".{archive.name}.backup.{token}")
    moved_out = False
    moved_archive = False
    had_out = out.exists()
    had_archive = archive.exists()
    try:
        package_manifest.verify(package, archive_temp)
        if had_out:
            shutil.move(str(out), str(out_backup))
            moved_out = True
        if had_archive:
            shutil.move(str(archive), str(archive_backup))
            moved_archive = True
        shutil.move(str(package), str(out))
        shutil.move(str(archive_temp), str(archive))
        package_manifest.verify(out, archive)
    except BaseException:
        if out.exists() and not had_out:
            shutil.rmtree(out, ignore_errors=True)
        if out.exists() and moved_out:
            shutil.rmtree(out, ignore_errors=True)
        if moved_out and out_backup.exists():
            shutil.move(str(out_backup), str(out))
        if archive.exists() and moved_archive:
            archive.unlink()
        if moved_archive and archive_backup.exists():
            shutil.move(str(archive_backup), str(archive))
        raise
    for backup in (out_backup, archive_backup):
        if backup.is_dir():
            shutil.rmtree(backup, ignore_errors=True)
        elif backup.exists():
            backup.unlink()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--package", required=True)
    parser.add_argument("--archive-temp", required=True)
    parser.add_argument("--output-dir", required=True)
    parser.add_argument("--archive", required=True)
    args = parser.parse_args()
    package = Path(args.package).resolve()
    archive_temp = Path(args.archive_temp).resolve()
    out = Path(os.path.abspath(args.output_dir))
    archive = Path(os.path.abspath(args.archive))
    if not package.is_dir():
        raise SystemExit(f"missing staged package directory: {package}")
    if not archive_temp.is_file():
        raise SystemExit(f"missing staged archive: {archive_temp}")
    if os.name == "nt":
        publish_fallback(package, archive_temp, out, archive)
    else:
        publish_posix(package, archive_temp, out, archive)


if __name__ == "__main__":
    main()
