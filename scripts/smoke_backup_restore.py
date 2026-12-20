"""Rehearse complete SQLite recovery through the production Docker image."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from urllib.error import HTTPError, URLError
from urllib.request import ProxyHandler, Request, build_opener
from uuid import uuid4


API_VERSION = "2026-11-08"
OWNER_EMAIL = "owner@workspace.local"
GUEST_EMAIL = "alex@workspace.local"
SOURCE_DATABASE = "/data/ion-of-notes.sqlite3"
RESTORED_DATABASE = "/data/ion-of-notes/database.sqlite3"
VIDEO = bytes.fromhex("000000186674797069736f6d0000020069736f6d69736f32")
IMAGE = b'<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1" fill="red"/></svg>'
HTTP = build_opener(ProxyHandler({}))
ROOT = Path(__file__).resolve().parent.parent


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def docker(*args, capture=False, check=True, env=None):
    return subprocess.run(
        ["docker", *args], cwd=ROOT, check=check, env=env,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.PIPE if capture else None,
    )


class Api:
    def __init__(self, base):
        self.base = base

    def request(self, path, *, method="GET", token=None, body=None, mime=None):
        headers = {"ion-of-notes-version": API_VERSION}
        if token:
            headers["Authorization"] = f"Bearer {token}"
        if body is not None:
            if mime is None:
                body = json.dumps(body).encode()
                mime = "application/json"
            headers["Content-Type"] = mime
        request = Request(self.base + path, data=body, headers=headers, method=method)
        return HTTP.open(request, timeout=10)

    def data(self, path, **request):
        try:
            with self.request(path, **request) as response:
                payload = json.load(response)
        except HTTPError as error:
            message = error.read(1024).decode(errors="replace").strip()
            raise RuntimeError(f"{request.get('method', 'GET')} {path}: HTTP {error.code}. {message}") from error
        if isinstance(payload, dict):
            return payload.get("data", payload.get("results", payload))
        return payload

    def login(self, email, password):
        return self.data("/api/v2/auth/login", method="POST", body={
            "email": email, "password": password,
        })["token"]

    def video_bytes(self, video_id, token):
        with self.request(f"/api/v2/media/blob/{video_id}", token=token) as response:
            require(response.headers.get_content_type() == "video/mp4", "unexpected video MIME type")
            return response.read()

    def edit_page_title(self, path, token, title):
        page = self.data(path, token=token)
        page["title"] = title
        updated = self.data(path, method="PATCH", token=token, body=page)
        require(updated["title"] == title, "page edit did not return the updated title")


class Rehearsal:
    def __init__(self, options):
        self.options = options
        self.label = f"ion-recovery-{uuid4().hex[:12]}"
        self.source = f"{self.label}-source"
        self.recovered = f"{self.label}-recovered"
        self.rejected = f"{self.label}-rejected"
        self.backups = f"{self.label}-backups"
        self.server = f"{self.label}-server"
        self.owner_password = f"test-owner-{self.label}"
        self.guest_password = f"test-guest-{self.label}"

    def clean_up(self):
        docker("rm", "-f", self.server, capture=True, check=False)
        for volume in (self.source, self.recovered, self.rejected, self.backups):
            docker("volume", "rm", volume, capture=True, check=False)

    def validate_compose_configuration(self):
        import tempfile
        with tempfile.TemporaryDirectory() as temporary:
            secret = Path(temporary) / "owner_password.txt"
            secret.write_text(self.owner_password, encoding="utf-8")
            rendered = docker(
                "compose", "-f", "compose.yml", "config", "--format", "json",
                capture=True,
            ).stdout
            dev = json.loads(rendered)["services"]["ion-of-notes"]
            require(dev.get("environment", {}).get("ION_OF_NOTES_DATA_DIR") == "/data",
                    "compose.yml does not set ION_OF_NOTES_DATA_DIR=/data")
            require(dev.get("read_only") is True, "compose.yml lost read_only")
            require(any(str(volume.get("target", "")) == "/data"
                        for volume in dev.get("volumes", [])),
                    "compose.yml does not mount /data")
            rendered = docker(
                "compose", "-f", "compose.prod.yml", "--profile", "backup",
                "config", "--format", "json",
                env={
                    **os.environ,
                    "ION_OF_NOTES_DOMAIN": "localhost",
                    "ION_OF_NOTES_CADDYFILE": "./deploy/Caddyfile.local",
                },
                capture=True,
            ).stdout
            backup = json.loads(rendered)["services"]["backup"]
            command = " ".join(backup.get("command", []))
            require("--backup-workspace" in command,
                    "production backup profile is not a complete workspace bundle")
            require("/data/ion-of-notes/uploads" in command,
                    "production backup profile omits uploaded media")
            require(".backup '" not in command,
                    "production backup profile is still database-only")

    def start(self, volume, database, *, seed_owner=False):
        port = str(self.options.port) if self.options.port else ""
        # The image itself sets ION_OF_NOTES_DATA_DIR=/data; do not inject an
        # override that the shipped container configuration does not have.
        environment = []
        if seed_owner:
            environment += ["-e", f"ION_OF_NOTES_OWNER_PASSWORD={self.owner_password}"]
        docker("run", "-d", "--name", self.server, "-p", f"127.0.0.1:{port}:8787",
               "--read-only", "--tmpfs", "/tmp:size=64m", "--cap-drop", "ALL",
               "--security-opt", "no-new-privileges:true", *environment, "-v", f"{volume}:/data",
               self.options.image, "--serve", "0.0.0.0:8787", "--database", database,
               capture=True)
        binding = docker("port", self.server, "8787/tcp", capture=True).stdout.decode().strip()
        api = Api(f"http://{binding}")
        deadline = time.monotonic() + self.options.timeout
        while time.monotonic() < deadline:
            try:
                with api.request("/ready"):
                    return api
            except (URLError, TimeoutError):
                time.sleep(0.5)
        docker("logs", self.server, check=False)
        raise RuntimeError("server did not become ready")

    def stop(self):
        docker("stop", self.server, capture=True)
        docker("rm", self.server, capture=True)

    def operation(self, mounts, *arguments, entrypoint=None, check=True):
        run = ["run", "--rm"]
        if entrypoint:
            run += ["--entrypoint", entrypoint]
        for mount in mounts:
            run += ["-v", mount]
        return docker(*run, self.options.image, *arguments, capture=True, check=check)

    def backup(self, volume, database_name, bundle_name):
        self.operation([f"{volume}:/source", f"{self.backups}:/data"],
                       "--backup-workspace", f"/source/{database_name}",
                       "/source/ion-of-notes/uploads", f"/data/{bundle_name}")
        result = self.operation([f"{self.backups}:/data:ro"], f"/data/{bundle_name}/manifest.json",
                                entrypoint="cat")
        return json.loads(result.stdout)

    def check_rejections(self, video_id):
        backup = f"{self.backups}:/backup:ro"
        rejected = f"{self.rejected}:/data"
        self.operation([rejected], "-c", "printf 'invalid SQLite' > /data/corrupt.sqlite3", entrypoint="sh")
        failed = self.operation([rejected], "--restore", "/data/corrupt.sqlite3",
                                "/data/rejected.sqlite3", check=False)
        require(failed.returncode != 0 and b"SQLite integrity check" in failed.stderr,
                "restore did not report the corrupt database")
        self.operation([rejected], "-c", "test ! -e /data/rejected.sqlite3", entrypoint="sh")

        bundle = f"{self.backups}:/data"
        original = f"/data/bundle/uploads/{video_id}"
        moved = "/data/held-video"
        self.operation([bundle], original, moved, entrypoint="mv")
        try:
            failed = self.operation([backup, rejected], "--restore-workspace", "/backup/bundle",
                                    "/data/ion-of-notes", check=False)
            require(failed.returncode != 0 and video_id.encode() in failed.stderr,
                    "restore did not report the missing video bytes")
            self.operation([rejected], "-c", "test ! -e /data/ion-of-notes", entrypoint="sh")
        finally:
            self.operation([bundle], moved, original, entrypoint="mv")

    def run(self):
        print("Validate shipped Compose data root and complete backup profile", flush=True)
        self.validate_compose_configuration()
        print("Prepare accounts, shared content and media", flush=True)
        api = self.start(self.source, SOURCE_DATABASE, seed_owner=True)
        owner = api.login(OWNER_EMAIL, self.owner_password)
        invite = api.data("/api/v2/members/m-guest-1/invite", method="POST", token=owner)["token"]
        api.data("/api/v2/auth/register", method="POST", body={
            "email": GUEST_EMAIL, "password": self.guest_password, "invite_token": invite,
        })
        initial = "Backup rehearsal page"
        page_id = api.data("/api/v2/pages", method="POST", token=owner, body={
            "title": initial, "icon": "", "parent": None,
        })["id"]
        page_path = f"/api/v2/pages/{page_id}"
        api.data("/api/v2/shares", method="PUT", token=owner, body={
            "page_id": page_id, "subject": GUEST_EMAIL, "access": "View",
        })
        for title in (f"{initial} v1", f"{initial} v2"):
            api.edit_page_title(page_path, owner, title)
        final_source_title = f"{initial} v2"
        history_path = f"/api/pages/{page_id}/versions"

        note = "Recovered discussion"
        comment = api.data("/api/v2/comments", method="POST", token=owner, body={
            "parent": {"type": "page_id", "page_id": page_id},
            "rich_text": [{"type": "text", "text": {"content": note}, "plain_text": note,
                           "annotations": {"bold": False, "italic": False, "strikethrough": False,
                                           "underline": False, "code": False, "color": "default"}}],
        })
        database_id = api.data("/api/v2/databases", method="POST", token=owner, body={
            "title": "Recovered database", "parent_page_id": page_id, "is_inline": True,
        })["id"]
        database_path = f"/api/v2/databases/{database_id}"
        database = api.data(database_path, token=owner)
        image_id = api.data(f"/api/v2/media?page_id={page_id}", method="POST", token=owner,
                            body=IMAGE, mime="image/svg+xml")["id"]
        image_path = f"/api/v2/media/{image_id}"
        image_bytes = api.data(image_path, token=owner)["data"]
        video_id = api.data(f"/api/v2/media/video?page_id={page_id}", method="POST", token=owner,
                            body=VIDEO, mime="video/mp4")["id"]
        require(api.video_bytes(video_id, owner) == VIDEO, "source video bytes differ from upload")
        history = api.data(history_path, token=owner)
        require(isinstance(history, list) and len(history) >= 2, "expected multiple page versions")
        self.stop()

        print("Back up the stopped source and discard its volume", flush=True)
        manifest = self.backup(self.source, "ion-of-notes.sqlite3", "bundle")
        video_integrity = {"bytes": len(VIDEO), "sha256": hashlib.sha256(VIDEO).hexdigest()}
        require(manifest["uploads"].get(video_id) == video_integrity, "bundle manifest omitted the video")
        docker("volume", "rm", self.source, capture=True)
        self.check_rejections(video_id)

        print("Restore into a new volume and verify both accounts", flush=True)
        self.operation([f"{self.recovered}:/data", f"{self.backups}:/backup:ro"],
                       "--restore-workspace", "/backup/bundle", "/data/ion-of-notes")
        api = self.start(self.recovered, RESTORED_DATABASE)
        owner = api.login(OWNER_EMAIL, self.owner_password)
        guest = api.login(GUEST_EMAIL, self.guest_password)
        require(api.data(page_path, token=guest)["title"] == final_source_title, "guest share did not survive")
        require(api.data(history_path, token=owner) == history, "page history did not survive")
        require(api.data(f"/api/v2/comments/{comment['id']}", token=owner)["rich_text"] == comment["rich_text"],
                "comment did not survive")
        require(api.data(database_path, token=owner) == database, "database did not survive")
        require(api.data(image_path, token=owner)["data"] == image_bytes, "image bytes did not survive")
        require(api.video_bytes(video_id, owner) == VIDEO, "video bytes did not survive")

        print("Edit, restart and create a second complete backup", flush=True)
        edited = f"{initial} after recovery"
        api.edit_page_title(page_path, owner, edited)
        self.stop()
        api = self.start(self.recovered, RESTORED_DATABASE)
        owner = api.login(OWNER_EMAIL, self.owner_password)
        require(api.data(page_path, token=owner)["title"] == edited, "post-recovery edit did not survive restart")
        require(api.video_bytes(video_id, owner) == VIDEO, "video changed after restart")
        self.stop()
        second = self.backup(self.recovered, "ion-of-notes/database.sqlite3", "second-bundle")
        require(second["workspace_revision"] > manifest["workspace_revision"], "second backup missed the edit")
        require(second["uploads"].get(video_id) == video_integrity, "second backup missed the video")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", nargs="?", default="ion-of-notes-server:local")
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--port", type=int, default=os.environ.get("BACKUP_SMOKE_PORT", "0"))
    parser.add_argument("--timeout", type=int, default=120)
    options = parser.parse_args()
    try:
        docker("info", capture=True)
        if not options.skip_build:
            docker("build", "-t", options.image, ".")
        rehearsal = Rehearsal(options)
        try:
            rehearsal.run()
        finally:
            rehearsal.clean_up()
    except subprocess.CalledProcessError as error:
        detail = (error.stderr or b"").decode(errors="replace").strip()
        print(f"BACKUP/RESTORE SMOKE FAILED: Docker exited {error.returncode}. {detail}", file=sys.stderr)
        return 1
    except (OSError, RuntimeError, ValueError, KeyError) as error:
        print(f"BACKUP/RESTORE SMOKE FAILED: {error}", file=sys.stderr)
        return 1
    print("BACKUP/RESTORE SMOKE PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
