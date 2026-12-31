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
import ctypes
import datetime
import errno
import hashlib
import json
import os
import shutil
import sys
import uuid
from contextlib import contextmanager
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


def exchange_directory(directory: Path, link: Path) -> None:
    """Exchange a public directory and a sibling symlink in one filesystem operation."""
    renameat2 = getattr(ctypes.CDLL(None, use_errno=True), "renameat2", None)
    if not sys.platform.startswith("linux") or renameat2 is None:
        raise OSError(errno.ENOTSUP, "atomic legacy directory migration is unavailable", directory)
    renameat2.argtypes = (ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint)
    renameat2.restype = ctypes.c_int
    at_fdcwd = -100
    rename_exchange = 2
    if renameat2(at_fdcwd, os.fsencode(directory), at_fdcwd, os.fsencode(link), rename_exchange):
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code), directory)


def replace_symlink(link: Path, target: Path) -> None:
    link.parent.mkdir(parents=True, exist_ok=True)
    temp = link.parent / f".{link.name}.tmp.{os.getpid()}.{uuid.uuid4().hex[:8]}"
    os.symlink(relative_target(target, link), temp)
    try:
        if not link.is_symlink() and link.is_dir():
            exchange_directory(link, temp)
            shutil.rmtree(temp, ignore_errors=True)
        else:
            os.replace(temp, link)
    finally:
        if temp.is_symlink():
            temp.unlink()


def migrate_legacy(out: Path, archive: Path, root: Path) -> Path | None:
    """Keep both public paths readable while converting the verified legacy pair."""
    if not out.exists() and not archive.exists():
        return None
    if out.is_symlink() and archive.is_symlink():
        if root in out.resolve(strict=False).parents and root in archive.resolve(strict=False).parents:
            return None

    current = root / "current"
    if current.is_symlink():
        legacy = current.resolve()
        package_manifest.verify(legacy / "package", legacy / archive.name)
    else:
        # An older publisher could have moved one public path into a legacy
        # directory before it stopped. Include the preserved file as a source.
        interrupted = sorted(root.glob("legacy-*"), reverse=True)
        source_dir = out if out.is_dir() else next(
            (path / "package" for path in interrupted if (path / "package").is_dir()), None
        )
        source_archive = archive if archive.is_file() else next(
            (path / archive.name for path in interrupted if (path / archive.name).is_file()), None
        )
        if source_dir is None or source_archive is None:
            return None
        legacy = root / f"legacy-{uuid.uuid4().hex}"
        legacy.mkdir(parents=True, exist_ok=False)
        try:
            shutil.copytree(source_dir, legacy / "package", symlinks=True)
            shutil.copy2(source_archive, legacy / archive.name)
            package_manifest.verify(legacy / "package", legacy / archive.name)
            replace_symlink(current, legacy)
        except BaseException:
            if current.resolve() != legacy:
                shutil.rmtree(legacy, ignore_errors=True)
            raise

    replace_symlink(out, current / "package")
    replace_symlink(archive, current / archive.name)
    return legacy


@contextmanager
def publication_lock(out: Path):
    """Serialize POSIX and fallback publication/recovery for one public path."""
    out.parent.mkdir(parents=True, exist_ok=True)
    lock_path = out.with_name(f".{out.name}.publish.lock")
    lock = lock_path.open("a+b")
    try:
        if os.name == "nt":
            import msvcrt

            if lock.seek(0, os.SEEK_END) == 0:
                lock.write(b"\0")
                lock.flush()
            lock.seek(0)
            msvcrt.locking(lock.fileno(), msvcrt.LK_LOCK, 1)
            try:
                yield
            finally:
                lock.seek(0)
                msvcrt.locking(lock.fileno(), msvcrt.LK_UNLCK, 1)
        else:
            import fcntl

            fcntl.flock(lock.fileno(), fcntl.LOCK_EX)
            try:
                yield
            finally:
                fcntl.flock(lock.fileno(), fcntl.LOCK_UN)
    finally:
        lock.close()


def publish_posix(package: Path, archive_temp: Path, out: Path, archive: Path) -> None:
    with publication_lock(out):
        publish_generation(package, archive_temp, out, archive)


def publish_generation(package: Path, archive_temp: Path, out: Path, archive: Path) -> None:
    root = release_root_for(out, archive)
    root.mkdir(parents=True, exist_ok=True)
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
        migrate_legacy(out, archive, root)
        if not current.is_symlink():
            replace_symlink(current, generation)
        # Once the aliases are installed, the single pointer promotes the pair.
        replace_symlink(out, current / "package")
        replace_symlink(archive, current / archive.name)
        replace_symlink(current, generation)
    except BaseException:
        if current.resolve() != generation:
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


def fallback_journal_path(root: Path) -> Path:
    return root / "fallback-journal.json"


def sync_directory(path: Path) -> None:
    try:
        descriptor = os.open(path, os.O_RDONLY)
    except OSError:
        return
    try:
        os.fsync(descriptor)
    except OSError:
        pass
    finally:
        os.close(descriptor)


def write_fallback_journal(root: Path, journal: dict) -> None:
    path = fallback_journal_path(root)
    temp = path.with_name(f".{path.name}.tmp.{os.getpid()}.{uuid.uuid4().hex[:8]}")
    with temp.open("w", encoding="utf-8") as file:
        file.write(json.dumps(journal, indent=2) + "\n")
        file.flush()
        os.fsync(file.fileno())
    os.replace(temp, path)
    sync_directory(root)


def clear_fallback_journal(root: Path) -> None:
    try:
        fallback_journal_path(root).unlink()
    except FileNotFoundError:
        return
    sync_directory(root)


def path_present(path: Path) -> bool:
    return path.exists() or path.is_symlink()


def remove_public_path(path: Path) -> None:
    if not path_present(path):
        return
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    else:
        path.unlink()


def verified_pair(out: Path, archive: Path) -> bool:
    try:
        package_manifest.verify(out, archive)
        return True
    except BaseException:
        return False


def recover_fallback(out: Path, archive: Path) -> None:
    """Recover an interrupted fallback publication under the publication lock."""
    with publication_lock(out):
        _recover_fallback_locked(out, archive)


def _recover_fallback_locked(out: Path, archive: Path) -> None:
    """Recover an interrupted fallback publication from its durable journal.

    Recovery is idempotent at every public-path move: an already verified
    public pair is kept, otherwise a complete staged generation is rolled
    forward after backing up any remaining old path, and finally the previous
    pair is restored without deleting an artifact whose backup was never made.
    """
    root = release_root_for(out, archive)
    path = fallback_journal_path(root)
    if not path.exists():
        return
    journal = json.loads(path.read_text())
    generation = root / journal["generation"]
    out_backup = Path(journal["out_backup"])
    archive_backup = Path(journal["archive_backup"])
    archive_name = archive.name
    had_out = bool(journal.get("had_out"))
    had_archive = bool(journal.get("had_archive"))

    def cleanup() -> None:
        if path_present(out_backup):
            remove_public_path(out_backup)
        if path_present(archive_backup):
            remove_public_path(archive_backup)
        shutil.rmtree(generation, ignore_errors=True)
        clear_fallback_journal(root)

    if verified_pair(out, archive):
        cleanup()
        return

    def install_new(new_path: Path, public: Path, backup: Path, had_artifact: bool) -> bool:
        if path_present(new_path):
            if path_present(public):
                if path_present(backup):
                    remove_public_path(public)
                elif had_artifact:
                    shutil.move(str(public), str(backup))
                else:
                    remove_public_path(public)
            shutil.move(str(new_path), str(public))
            return True
        return path_present(public)

    try:
        package_ready = install_new(
            generation / "package", out, out_backup, had_out
        )
        archive_ready = install_new(
            generation / archive_name, archive, archive_backup, had_archive
        )
        if package_ready and archive_ready and verified_pair(out, archive):
            cleanup()
            return
    except BaseException:
        pass

    try:
        if path_present(out_backup):
            remove_public_path(out)
            shutil.move(str(out_backup), str(out))
        elif not had_out:
            remove_public_path(out)
        # With no backup and had_out, the public path is the untouched or
        # already-restored original; never delete it during rollback.
        if path_present(archive_backup):
            remove_public_path(archive)
            shutil.move(str(archive_backup), str(archive))
        elif not had_archive:
            remove_public_path(archive)
        if (had_out or had_archive) and not verified_pair(out, archive):
            raise RuntimeError("fallback rollback did not restore a verified pair")
        shutil.rmtree(generation, ignore_errors=True)
        clear_fallback_journal(root)
    except BaseException:
        raise


def publish_fallback(package: Path, archive_temp: Path, out: Path, archive: Path) -> None:
    """Recoverable publication for platforms without reliable symlinks.

    A verified generation is staged first and a durable journal records every
    public-path move. Abrupt termination leaves the journal for the next
    publisher startup, which completes or rolls back the transaction.
    """
    root = release_root_for(out, archive)
    root.mkdir(parents=True, exist_ok=True)
    with publication_lock(out):
        _recover_fallback_locked(out, archive)
        token = f"{os.getpid()}.{uuid.uuid4().hex[:8]}"
        generation_name = f"fallback-gen-{token}"
        generation = root / generation_name
        generation.mkdir(parents=True, exist_ok=False)
        out_backup = out.with_name(f".{out.name}.backup.{token}")
        archive_backup = archive.with_name(f".{archive.name}.backup.{token}")
        had_out = out.exists()
        had_archive = archive.exists()
        try:
            shutil.move(str(package), str(generation / "package"))
            shutil.move(str(archive_temp), str(generation / archive.name))
            package_manifest.verify(generation / "package", generation / archive.name)
        except BaseException:
            shutil.rmtree(generation, ignore_errors=True)
            raise
        journal = {
            "out": str(out),
            "archive": str(archive),
            "generation": generation_name,
            "owner": token,
            "pid": os.getpid(),
            "out_backup": str(out_backup),
            "archive_backup": str(archive_backup),
            "had_out": had_out,
            "had_archive": had_archive,
            "phase": "prepared",
        }
        write_fallback_journal(root, journal)
        try:
            if had_out:
                shutil.move(str(out), str(out_backup))
            if had_archive:
                shutil.move(str(archive), str(archive_backup))
            journal["phase"] = "backed_up"
            write_fallback_journal(root, journal)
            shutil.move(str(generation / "package"), str(out))
            journal["phase"] = "package_installed"
            write_fallback_journal(root, journal)
            shutil.move(str(generation / archive.name), str(archive))
            journal["phase"] = "complete"
            write_fallback_journal(root, journal)
            package_manifest.verify(out, archive)
        except BaseException:
            try:
                _recover_fallback_locked(out, archive)
            except BaseException:
                pass
            raise
        if out_backup.exists():
            shutil.rmtree(out_backup, ignore_errors=True)
        if archive_backup.exists():
            archive_backup.unlink()
        shutil.rmtree(generation, ignore_errors=True)
        clear_fallback_journal(root)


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
