"""Verify uploaded media persists in the shipped image's /data volume.

Uses no ad-hoc ION_OF_NOTES_DATA_DIR override: the image/compose data root
must place uploads under /data. Creates a container, uploads a video and an
image through the API, removes the container, recreates it on the same volume
and verifies both bodies still match.
"""

import argparse
import json
import os
import subprocess
from urllib.request import ProxyHandler, Request, build_opener
from uuid import uuid4

API_VERSION = "2026-11-08"
VIDEO = bytes.fromhex("000000186674797069736f6d0000020069736f6d69736f32")
IMAGE = b'<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1" fill="red"/></svg>'
HTTP = build_opener(ProxyHandler({}))


def docker(*args, capture=False, check=True):
    return subprocess.run(
        ["docker", *args], check=check,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.PIPE if capture else None,
    )


def call(base, path, *, method="GET", token=None, body=None, mime=None, raw=False):
    headers = {"ion-of-notes-version": API_VERSION}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    if body is not None:
        if mime:
            headers["Content-Type"] = mime
        else:
            body = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
    request = Request(base + path, data=body, headers=headers, method=method)
    with HTTP.open(request, timeout=15) as response:
        data = response.read()
        return data if raw else json.loads(data).get("data")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", nargs="?", default="ion-of-notes-server:local")
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--port", type=int, default=0)
    options = parser.parse_args()
    if not options.skip_build:
        docker("build", "-t", options.image, ".")
    label = f"ion-upload-{uuid4().hex[:10]}"
    volume = f"{label}-data"
    container = f"{label}-server"
    password = f"test-owner-{label}"
    try:
        docker("volume", "create", volume, capture=True)

        def start():
            docker("run", "-d", "--name", container,
                   "-p", f"127.0.0.1:{options.port or 0}:8787",
                   "--read-only", "--tmpfs", "/tmp:size=64m", "--cap-drop", "ALL",
                   "--security-opt", "no-new-privileges:true",
                   "-e", f"ION_OF_NOTES_OWNER_PASSWORD={password}",
                   "-v", f"{volume}:/data", options.image,
                   "--serve", "0.0.0.0:8787", "--database", "/data/ion-of-notes.sqlite3",
                   capture=True)
            binding = docker("port", container, "8787/tcp", capture=True).stdout.decode().strip()
            base = f"http://{binding}"
            import time
            deadline = time.monotonic() + 60
            while time.monotonic() < deadline:
                try:
                    with HTTP.open(base + "/ready", timeout=3):
                        return base
                except Exception:
                    time.sleep(0.5)
            raise RuntimeError("server did not become ready")

        def stop():
            docker("rm", "-f", container, capture=True, check=False)

        base = start()
        token = call(base, "/api/v2/auth/login", method="POST",
                     body={"email": "owner@workspace.local", "password": password})["token"]
        video_id = call(base, "/api/v2/media/video?page_id=p-home", method="POST",
                        token=token, body=VIDEO, mime="video/mp4")["id"]
        image_id = call(base, "/api/v2/media", method="POST", token=token,
                        body=IMAGE, mime="image/svg+xml")["id"]
        assert call(base, f"/api/v2/media/blob/{video_id}", token=token, raw=True) == VIDEO
        image_before = call(base, f"/api/v2/media/{image_id}", token=token)
        stop()
        base = start()
        token = call(base, "/api/v2/auth/login", method="POST",
                     body={"email": "owner@workspace.local", "password": password})["token"]
        assert call(base, f"/api/v2/media/blob/{video_id}", token=token, raw=True) == VIDEO
        assert call(base, f"/api/v2/media/{image_id}", token=token) == image_before
        print("upload persistence verified across container recreation")
    finally:
        docker("rm", "-f", container, capture=True, check=False)
        docker("volume", "rm", volume, capture=True, check=False)


if __name__ == "__main__":
    main()
