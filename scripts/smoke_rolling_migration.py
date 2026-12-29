#!/usr/bin/env python3
"""Independent cross-version rolling migration rehearsal (specs 474 and 495).

Python engine behind scripts/bash/smoke-rolling-migration.sh; mirrors the
PowerShell counterpart in scripts/powershell/smoke-rolling-migration.ps1.
Requires Docker and a local git checkout.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import random
import re
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


class Failure(RuntimeError):
    pass


def run(command: list[str], cwd: Path | None = None, check: bool = False) -> subprocess.CompletedProcess:
    return subprocess.run(command, cwd=cwd, capture_output=True, check=False) if not check else subprocess.run(command, cwd=cwd, capture_output=True, check=True)


def docker(*args: str, check: bool = True) -> subprocess.CompletedProcess:
    result = subprocess.run(["docker", *args], capture_output=True, check=False)
    if check and result.returncode != 0:
        raise Failure(f"docker {' '.join(args)} failed: {result.stderr.decode(errors='replace').strip()}")
    return result


def request(method: str, url: str, token: str = "", body=None, versioned: bool = False,
            data: bytes | None = None, content_type: str | None = None, range_header: str = "",
            timeout: float = 30.0) -> tuple[int, bytes]:
    headers = {}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    if versioned or "/api/v2/" in url:
        headers["Ion-Of-Notes-Version"] = "2026-11-08"
    if range_header:
        headers["Range"] = range_header
    payload = data
    if body is not None:
        payload = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
    elif content_type and data is not None:
        headers["Content-Type"] = content_type
    req = urllib.request.Request(url, data=payload, headers=headers, method=method.upper())
    try:
        with urllib.request.urlopen(req, timeout=timeout) as response:
            return response.status, response.read()
    except urllib.error.HTTPError as error:
        return error.code, error.read()


def invoke_json(method: str, url: str, token: str = "", body=None, versioned: bool = False, timeout: float = 30.0):
    status, raw = request(method, url, token=token, body=body, versioned=versioned, timeout=timeout)
    try:
        parsed = json.loads(raw.decode()) if raw else None
    except json.JSONDecodeError:
        parsed = None
    return status, raw, parsed


def hash_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def new_video(length: int, seed: int) -> bytes:
    data = bytearray(os.urandom(length))
    header = bytes([0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6f, 0x6d,
                    0x00, 0x00, 0x02, 0x00, 0x69, 0x73, 0x6f, 0x6d, 0x69, 0x73, 0x6f, 0x32])
    data[:len(header)] = header
    data[len(header)] = seed % 256
    return bytes(data)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--previous-ref", default="b3c920e")
    parser.add_argument("--previous-image", default="ion-of-notes-server:rolling-prev")
    parser.add_argument("--next-image", default="ion-of-notes-server:rolling-next")
    parser.add_argument("--postgres-image", default="postgres:16-alpine")
    parser.add_argument("--redis-image", default="redis:7-alpine")
    parser.add_argument("--timeout", type=int, default=120)
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()

    suffix = uuid.uuid4().hex[:8]
    network = f"ion-rm-net-{suffix}"
    pg = f"ion-rm-pg-{suffix}"
    redis = f"ion-rm-redis-{suffix}"
    node_a = f"ion-rm-a-{suffix}"
    node_b = f"ion-rm-b-{suffix}"
    old_guard = f"ion-rm-old-guard-{suffix}"
    worktree = Path(tempfile.gettempdir()) / f"ion-rolling-src-{suffix}"
    password = "rolling-smoke-password"
    owner_password = "rolling-owner-secret"
    owner_email = "owner@workspace.local"
    database = "ion_rolling"
    port_a = random.randrange(28000, 30000)
    port_b = port_a + 1
    base_a = f"http://127.0.0.1:{port_a}"
    base_b = f"http://127.0.0.1:{port_b}"
    summary_path = ROOT / "target" / "rolling-migration"
    summary_file = summary_path / "summary.json"
    containers: list[str] = []
    scenarios: dict[str, str] = {}
    worktree_added = False
    built_previous = False
    built_next = False

    def fail(message: str):
        raise Failure(message)

    def note(name: str, value: str = "passed"):
        scenarios[name] = value
        print(f"[{name}] {value}", flush=True)

    def source_schema_version(source: str) -> int:
        match = re.search(r"let latest = (\d+)i32;", source)
        if not match:
            fail("could not derive PostgreSQL schema version from source migration runner")
        return int(match.group(1))

    previous_text = run(["git", "show", f"{args.previous_ref}:src/store/postgres/migrations.rs"], cwd=ROOT).stdout.decode()
    if not previous_text:
        previous_text = run(["git", "show", f"{args.previous_ref}:src/store/postgres.rs"], cwd=ROOT).stdout.decode()
    if not previous_text:
        fail(f"could not read previous source schema at {args.previous_ref}")
    previous_schema = source_schema_version(previous_text)
    migrations = ROOT / "src/store/postgres/migrations.rs"
    if not migrations.exists():
        migrations = ROOT / "src/store/postgres.rs"
    current_schema = source_schema_version(migrations.read_text())
    if current_schema <= previous_schema:
        fail(f"current schema {current_schema} must be newer than previous schema {previous_schema}")

    def wait_container(name: str, command: list[str], seconds: int):
        end = time.time() + seconds
        while time.time() < end:
            if docker("exec", name, *command, check=False).returncode == 0:
                return
            time.sleep(0.5)
        fail(f"{name} did not become ready")

    def wait_http(url: str, seconds: int):
        end = time.time() + seconds
        last = (0, b"")
        while time.time() < end:
            try:
                status, body = request("GET", url, timeout=5)
                last = (status, body)
                if status == 200:
                    return
            except Exception as error:  # noqa: BLE001
                last = (0, str(error).encode())
            time.sleep(0.5)
        fail(f"{url} did not become ready: {last[0]} {last[1][:200]!r}")

    def start_tracked(name: str, docker_args: list[str]):
        docker("run", "-d", "--name", name, *docker_args)
        if name not in containers:
            containers.append(name)

    def start_node(name: str, node_id: str, port: int, server_image: str):
        env_args = [
            "-e", "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
            "-e", f"ION_OF_NOTES_NODE_ID={node_id}",
            "-e", "ION_OF_NOTES_DATABASE_BACKEND=postgres",
            "-e", "ION_OF_NOTES_MEDIA_BACKEND=shared",
            "-e", "ION_OF_NOTES_REALTIME_BACKEND=shared",
            "-e", "ION_OF_NOTES_WORKER_BACKEND=shared",
            "-e", f"ION_OF_NOTES_POSTGRES_URL=postgres://postgres:{password}@{pg}:5432/{database}",
            "-e", f"ION_OF_NOTES_REDIS_URL=redis://{redis}:6379",
            "-e", f"ION_OF_NOTES_OWNER_PASSWORD={owner_password}",
        ]
        docker_args = ["--network", network, "-p", f"127.0.0.1:{port}:8787", *env_args,
                       server_image, "--serve", "0.0.0.0:8787"]
        start_tracked(name, docker_args)

    def login(base: str) -> str:
        status, raw, parsed = invoke_json("POST", f"{base}/api/v2/auth/login",
                                          body={"email": owner_email, "password": owner_password}, versioned=True)
        if status != 200:
            fail(f"login failed: {status} {raw.decode(errors='replace')}")
        return parsed["data"]["token"]

    def db_scalar(sql: str) -> str:
        result = docker("exec", pg, "psql", "-U", "postgres", "-d", database, "-t", "-A", "-c", sql)
        if result.returncode != 0:
            fail(f"psql query failed: {sql}")
        return result.stdout.decode().splitlines()[0].strip()

    def assert_schema(expected: int):
        actual = int(db_scalar("SELECT MAX(version) FROM schema_migrations"))
        if actual != expected:
            fail(f"expected schema version {expected}, found {actual}")

    def upload_video(base: str, token: str, data: bytes) -> str:
        status, raw = request("POST", f"{base}/api/v2/media/video?page_id=p-home", token=token,
                              data=data, content_type="video/mp4")
        if status != 201:
            fail(f"video upload on {base} failed: {status} {raw.decode(errors='replace')}")
        return json.loads(raw)["data"]["id"]

    def assert_video(base: str, token: str, upload_id: str, data: bytes, label: str):
        status, full = request("GET", f"{base}/api/v2/media/blob/{upload_id}", token=token)
        if status != 200 or len(full) != len(data):
            fail(f"{label} full media read failed on {base}: {status} {len(full)}")
        if hash_bytes(full) != hash_bytes(data):
            fail(f"{label} full media digest mismatch on {base}")
        start, length = 17, 4096
        status, ranged = request("GET", f"{base}/api/v2/media/blob/{upload_id}", token=token,
                                 range_header=f"bytes={start}-{start + length - 1}")
        if status != 206 or len(ranged) != length:
            fail(f"{label} range read failed on {base}: {status} {len(ranged)}")
        if ranged != data[start:start + length]:
            fail(f"{label} range byte mismatch on {base}")

    def assert_title(base: str, token: str, page_id: str, expected: str):
        status, raw, parsed = invoke_json("GET", f"{base}/api/pages/{page_id}", token)
        if status != 200 or parsed["data"]["title"] != expected:
            fail(f"page title mismatch on {base}: expected '{expected}', got {status} {raw[:200]!r}")

    def set_title(base: str, token: str, page_id: str, title: str):
        status, raw, parsed = invoke_json("GET", f"{base}/api/pages/{page_id}", token)
        if status != 200:
            fail(f"read page before update failed on {base}")
        page = parsed["data"]
        page["title"] = title
        status, raw, _ = invoke_json("PATCH", f"{base}/api/pages/{page_id}", token, page)
        if status != 200:
            fail(f"write page on {base} failed: {status} {raw[:200]!r}")

    def replace_node(name: str, node_id: str, port: int, server_image: str):
        docker("stop", name)
        docker("rm", name)
        start_node(name, node_id, port, server_image)

    try:
        docker("network", "create", network)
        if not args.skip_build:
            result = run(["git", "worktree", "add", "--detach", str(worktree), args.previous_ref], cwd=ROOT)
            if result.returncode != 0:
                fail(f"could not create previous worktree at {args.previous_ref}")
            worktree_added = True
            docker("build", "--build-arg", "ION_SERVER_FEATURES=external", "-t", args.previous_image, str(worktree))
            built_previous = True
            docker("build", "--build-arg", "ION_SERVER_FEATURES=external", "-t", args.next_image, str(ROOT))
            built_next = True
        previous_image_id = docker("image", "inspect", "-f", "{{.Id}}", args.previous_image).stdout.decode().strip()
        next_image_id = docker("image", "inspect", "-f", "{{.Id}}", args.next_image).stdout.decode().strip()
        if not previous_image_id or not next_image_id:
            fail("missing previous or next image")
        if previous_image_id == next_image_id:
            fail("previous and next images must differ")
        previous_revision = run(["git", "rev-parse", args.previous_ref], cwd=ROOT).stdout.decode().strip()
        current_revision = run(["git", "rev-parse", "HEAD"], cwd=ROOT).stdout.decode().strip()
        dirty = bool(run(["git", "status", "--porcelain"], cwd=ROOT).stdout.decode().strip())

        start_tracked(pg, ["--network", network, "-e", f"POSTGRES_PASSWORD={password}",
                           "-e", f"POSTGRES_DB={database}", args.postgres_image])
        start_tracked(redis, ["--network", network, args.redis_image])
        wait_container(pg, ["pg_isready", "-h", "127.0.0.1", "-U", "postgres"], args.timeout)
        wait_container(redis, ["redis-cli", "ping"], args.timeout)
        pg_version = db_scalar("SHOW server_version")
        redis_info = docker("exec", redis, "redis-cli", "INFO", "server").stdout.decode()
        redis_version = next((line.strip() for line in redis_info.splitlines() if "redis_version" in line), "")

        start_node(node_a, "node-a", port_a, args.previous_image)
        start_node(node_b, "node-b", port_b, args.previous_image)
        wait_http(f"{base_a}/ready", args.timeout)
        wait_http(f"{base_b}/ready", args.timeout)
        assert_schema(previous_schema)
        note(f"initial-v{previous_schema}-nodes",
             f"two v{previous_schema} nodes ready; schema version {previous_schema}")

        token = login(base_a)
        status, raw, parsed = invoke_json("POST", f"{base_a}/api/pages", token,
                                          {"title": "V6 before rolling", "icon": "V", "parent": None})
        if status != 201:
            fail(f"old-schema page create failed: {status} {raw[:200]!r}")
        page_id = parsed["data"]["id"]
        old_video = new_video(524288, 1)
        old_hash = hash_bytes(old_video)
        old_media_id = upload_video(base_a, token, old_video)
        assert_video(base_b, token, old_media_id, old_video, "old-schema initial media")
        note(f"initial-v{previous_schema}-data",
             f"page and 512 KiB old-schema media {old_media_id} ({old_hash}) read from both old-schema nodes")

        status, raw, _ = invoke_json("POST", f"{base_b}/api/v2/crdt/sync", token, {"page_id": "p-home"}, versioned=True)
        if status != 200:
            fail(f"old-schema CRDT seed failed: {status} {raw[:200]!r}")
        status, raw, parsed = invoke_json("GET", f"{base_a}/api/pages/p-home", token)
        home_data = parsed["data"]
        home_data["title"] = "V6 CRDT base"
        status, raw, _ = invoke_json("PATCH", f"{base_a}/api/v2/pages/p-home", token, home_data, versioned=True)
        if status != 200:
            fail(f"old-schema CRDT page replacement failed: {status} {raw[:200]!r}")
        status_a, raw_a, sync_old_a = invoke_json("POST", f"{base_a}/api/v2/crdt/sync", token,
                                                  {"page_id": "p-home", "state_vector": None}, versioned=True)
        status_b, raw_b, sync_old_b = invoke_json("POST", f"{base_b}/api/v2/crdt/sync", token,
                                                  {"page_id": "p-home", "state_vector": None}, versioned=True)
        if status_a != 200 or status_b != 200:
            fail("old-schema CRDT sync failed")
        if sync_old_a["data"]["state_vector"] != sync_old_b["data"]["state_vector"]:
            fail("old-schema nodes have divergent CRDT state vectors")
        note(f"initial-v{previous_schema}-crdt",
             f"v{previous_schema} REST replacement and CRDT state vectors converged")

        workspace_id = db_scalar("SELECT json::jsonb->'settings'->>'id' FROM workspace_meta WHERE id=1")
        if not workspace_id:
            fail("could not read workspace id for publication fixture")
        legacy_seq = int(db_scalar(
            f"SELECT COALESCE(MAX(last_seq), 0) FROM cluster_event_sequences WHERE workspace_id='{workspace_id}'")) + 1
        legacy_event_json = '{"kind":"access_changed","node_id":"node-old","reason":"rolling legacy pending"}'
        db_scalar(
            f"INSERT INTO cluster_event_sequences (workspace_id, last_seq) VALUES ('{workspace_id}', {legacy_seq}) "
            "ON CONFLICT (workspace_id) DO UPDATE SET last_seq = EXCLUDED.last_seq; "
            "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json) "
            f"VALUES ('{workspace_id}', {legacy_seq}, 'rolling-legacy-publication', '{legacy_event_json}'); "
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json) "
            f"VALUES ('{workspace_id}', 'rolling-legacy-publication', '{legacy_event_json}')")

        replace_node(node_b, "node-b", port_b, args.next_image)
        wait_http(f"{base_b}/ready", args.timeout)
        assert_schema(current_schema)
        column_count = int(db_scalar(
            "SELECT COUNT(*) FROM information_schema.columns WHERE table_name='cluster_content_objects' AND column_name='size_bytes'"))
        if column_count != 1:
            fail("schema size_bytes column missing")
        trigger_count = int(db_scalar(
            "SELECT COUNT(*) FROM pg_trigger WHERE tgname='cluster_content_size_bytes' AND NOT tgisinternal"))
        if trigger_count != 1:
            fail("schema size trigger missing")
        legacy_null = db_scalar(
            f"SELECT size_bytes IS NULL FROM cluster_content_objects WHERE upload_id='{old_media_id}'")
        if legacy_null != "t":
            fail("previous-schema content row was unexpectedly rewritten during migration")
        legacy_identity = db_scalar(
            f"SELECT seq FROM cluster_event_publications WHERE workspace_id='{workspace_id}' AND publication_id='rolling-legacy-publication'")
        if int(legacy_identity) != legacy_seq:
            fail(f"migration did not backfill legacy publication identity: expected {legacy_seq}, got {legacy_identity}")
        status, raw, _ = invoke_json("GET", f"{base_b}/api/pages", token)
        if status != 200:
            fail(f"legacy pending publication recovery request failed: {status} {raw[:200]!r}")
        legacy_pending = int(db_scalar(
            f"SELECT COUNT(*) FROM cluster_publications WHERE workspace_id='{workspace_id}' AND publication_id='rolling-legacy-publication'"))
        if legacy_pending != 0:
            fail("legacy pending publication was not acknowledged")
        legacy_rows = int(db_scalar(
            f"SELECT COUNT(*) FROM cluster_events WHERE workspace_id='{workspace_id}' AND publication_id='rolling-legacy-publication'"))
        if legacy_rows != 1:
            fail(f"legacy publication event duplicated or lost: {legacy_rows} rows")
        legacy_latest = int(db_scalar(
            f"SELECT last_seq FROM cluster_event_sequences WHERE workspace_id='{workspace_id}'"))
        if legacy_latest != legacy_seq:
            fail(f"legacy publication recovery consumed a new sequence: {legacy_latest} vs {legacy_seq}")
        note("legacy-pending-publication-recovery",
             f"schema {current_schema} backfilled and acknowledged retained legacy publication at sequence {legacy_seq}")

        late_seq = legacy_seq + 1
        late_event_json = '{"kind":"access_changed","node_id":"node-old","reason":"rolling late publication"}'
        db_scalar(
            f"UPDATE cluster_event_sequences SET last_seq = {late_seq} WHERE workspace_id='{workspace_id}'; "
            "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json) "
            f"VALUES ('{workspace_id}', {late_seq}, 'rolling-late-publication', '{late_event_json}'); "
            "INSERT INTO cluster_publications (workspace_id, publication_id, event_json) "
            f"VALUES ('{workspace_id}', 'rolling-late-publication', '{late_event_json}')")
        status, raw, _ = invoke_json("GET", f"{base_b}/api/pages", token)
        if status != 200:
            fail(f"mixed-version publication retry failed: {status} {raw[:200]!r}")
        late_identity = db_scalar(
            f"SELECT COALESCE((SELECT seq FROM cluster_event_publications WHERE workspace_id='{workspace_id}' "
            "AND publication_id='rolling-late-publication'), -1)")
        if int(late_identity) != late_seq:
            late_pending = db_scalar(
                f"SELECT COUNT(*) FROM cluster_publications WHERE workspace_id='{workspace_id}' AND publication_id='rolling-late-publication'")
            late_event = db_scalar(
                f"SELECT COUNT(*) FROM cluster_events WHERE workspace_id='{workspace_id}' AND publication_id='rolling-late-publication'")
            latest = db_scalar(f"SELECT last_seq FROM cluster_event_sequences WHERE workspace_id='{workspace_id}'")
            fail("late previous-schema publication was not recovered at its original sequence: "
                 f"expected {late_seq}, got {late_identity} (pending {late_pending}, events {late_event}, latest {latest})")
        late_pending = int(db_scalar(
            f"SELECT COUNT(*) FROM cluster_publications WHERE workspace_id='{workspace_id}' AND publication_id='rolling-late-publication'"))
        if late_pending != 0:
            fail("late previous-schema pending publication was not acknowledged")
        late_rows = int(db_scalar(
            f"SELECT COUNT(*) FROM cluster_events WHERE workspace_id='{workspace_id}' AND publication_id='rolling-late-publication'"))
        if late_rows != 1:
            fail(f"late previous-schema publication event was duplicated: {late_rows} rows")
        late_latest = int(db_scalar(f"SELECT last_seq FROM cluster_event_sequences WHERE workspace_id='{workspace_id}'"))
        if late_latest != late_seq:
            fail(f"late publication recovery advanced sequence: {late_latest} vs {late_seq}")
        note("late-legacy-publication-recovery",
             f"previous-schema publication after v{current_schema} migration recovered at sequence {late_seq}")

        assert_video(base_b, token, old_media_id, old_video, "current-schema node reading legacy media")
        note(f"stage-b-schema-{current_schema}-upgrade",
             f"node B upgraded schema {previous_schema} to {current_schema} (size metadata + publication identity backfill), "
             "legacy row NULL and readable, pending publications recovered")

        set_title(base_a, token, page_id, "Written by old-schema node during mixed")
        assert_title(base_b, token, page_id, "Written by old-schema node during mixed")
        note("mixed-version-old-write", f"old-schema node A write read on schema-{current_schema} node B")
        set_title(base_b, token, page_id, "Written by current-schema node during mixed")
        assert_title(base_a, token, page_id, "Written by current-schema node during mixed")
        note("mixed-version-new-write", f"schema-{current_schema} node B write read on old-schema node A")

        new_video_bytes = new_video(393216, 2)
        new_hash = hash_bytes(new_video_bytes)
        new_media_id = upload_video(base_b, token, new_video_bytes)
        status, raw, _ = invoke_json("GET", f"{base_a}/api/v2/workspace", token, versioned=True)
        if status != 200:
            fail("old-schema node workspace sync failed")
        assert_video(base_a, token, new_media_id, new_video_bytes, "old-schema node reading current-schema media")
        new_size = db_scalar(f"SELECT size_bytes FROM cluster_content_objects WHERE upload_id='{new_media_id}'")
        if int(new_size) != len(new_video_bytes):
            fail(f"current-schema media row size_bytes mismatch: {new_size}")
        old_after_video = new_video(196608, 3)
        old_after_hash = hash_bytes(old_after_video)
        old_after_media_id = upload_video(base_a, token, old_after_video)
        status, raw, _ = invoke_json("GET", f"{base_b}/api/v2/workspace", token, versioned=True)
        if status != 200:
            fail("current-schema node workspace sync failed")
        assert_video(base_b, token, old_after_media_id, old_after_video,
                     "current-schema node reading media written by old-schema node")
        old_after_size = db_scalar(
            f"SELECT size_bytes FROM cluster_content_objects WHERE upload_id='{old_after_media_id}'")
        if int(old_after_size) != len(old_after_video):
            fail(f"trigger did not populate size_bytes for old-schema media write: {old_after_size}")
        note("mixed-version-content",
             "old/current-schema nodes read each other's 384 KiB / 192 KiB media; migrated size metadata exact "
             f"({new_media_id}, {old_after_media_id})")

        status, raw, mixed_home = invoke_json("GET", f"{base_b}/api/pages/p-home", token)
        mixed_data = mixed_home["data"]
        mixed_data["title"] = "Mixed version CRDT"
        status, raw, _ = invoke_json("PATCH", f"{base_b}/api/v2/pages/p-home", token, mixed_data, versioned=True)
        if status != 200:
            fail(f"mixed-version CRDT replacement failed: {status} {raw[:200]!r}")
        status_a, raw_a, mixed_a = invoke_json("POST", f"{base_a}/api/v2/crdt/sync", token,
                                               {"page_id": "p-home", "state_vector": None}, versioned=True)
        status_b, raw_b, mixed_b = invoke_json("POST", f"{base_b}/api/v2/crdt/sync", token,
                                               {"page_id": "p-home", "state_vector": None}, versioned=True)
        if status_a != 200 or status_b != 200:
            fail("mixed-version CRDT sync failed")
        if mixed_a["data"]["state_vector"] != mixed_b["data"]["state_vector"]:
            fail("mixed-version CRDT state vectors diverged")
        note("mixed-version-crdt",
             "current-schema REST replacement converged with old-schema node's CRDT projection")

        blocked_title = "Blocked old-schema write must not commit"
        status, raw, blocked_read = invoke_json("GET", f"{base_a}/api/pages/{page_id}", token)
        if status != 200:
            fail(f"blocked-write page read failed on {base_a}")
        blocked_page = blocked_read["data"]
        blocked_page["title"] = blocked_title
        blocked_body = json.dumps(blocked_page).encode()
        lock_proc = subprocess.Popen(
            ["docker", "exec", pg, "psql", "-U", "postgres", "-d", database, "-v", "ON_ERROR_STOP=1",
             "-c", "BEGIN; SELECT 1 FROM workspace_meta WHERE id = 1 FOR UPDATE; SELECT pg_sleep(5); COMMIT;"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        deadline = time.time() + 10
        while time.time() < deadline:
            if int(db_scalar("SELECT COUNT(*) FROM pg_stat_activity WHERE query LIKE '%pg_sleep(5)%'")) > 0:
                break
            time.sleep(0.2)
        else:
            lock_proc.kill()
            fail("blocked-write row lock was not established")
        write_result: list[int] = []

        def blocked_write():
            status_code, _ = request("PATCH", f"{base_a}/api/pages/{page_id}", token=token,
                                     data=blocked_body, content_type="application/json", timeout=20)
            write_result.append(status_code)

        writer = threading.Thread(target=blocked_write, daemon=True)
        writer.start()
        deadline = time.time() + 10
        while time.time() < deadline:
            if int(db_scalar(
                "SELECT COUNT(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND query LIKE '%workspace_meta%'")) > 0:
                break
            time.sleep(0.2)
        else:
            lock_proc.kill()
            fail("old-schema write never blocked on workspace_meta row lock")
        replace_node(node_a, "node-a", port_a, args.next_image)
        db_scalar("UPDATE cluster_workspace_leases SET owner = '', token = '', expires_at_ms = 0")
        lock_proc.wait(timeout=15)
        writer.join(timeout=15)
        wait_http(f"{base_a}/ready", args.timeout)
        assert_schema(current_schema)
        assert_title(base_a, token, page_id, "Written by current-schema node during mixed")
        assert_title(base_b, token, page_id, "Written by current-schema node during mixed")
        note("blocked-write-during-replacement",
             "old-schema write blocked on workspace_meta row lock was rolled back when node A was replaced; "
             "confirmed title preserved")
        assert_video(base_a, token, old_media_id, old_video, "upgraded A legacy media")
        assert_video(base_a, token, new_media_id, new_video_bytes, "upgraded A current-schema media")
        assert_video(base_a, token, old_after_media_id, old_after_video, "upgraded A old-after-migration media")
        assert_video(base_b, token, old_media_id, old_video, "final B legacy media")
        assert_video(base_b, token, new_media_id, new_video_bytes, "final B current-schema media")
        assert_video(base_b, token, old_after_media_id, old_after_video, "final B old-after-migration media")
        set_title(base_a, token, page_id, "After both nodes upgraded")
        assert_title(base_b, token, page_id, "After both nodes upgraded")
        note(f"stage-a-schema-{current_schema}-upgrade",
             f"node A replaced with schema {current_schema}; both nodes read all media and final mixed edit")

        start_tracked(old_guard, [
            "--network", network,
            "-e", "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
            "-e", "ION_OF_NOTES_NODE_ID=node-old-guard",
            "-e", "ION_OF_NOTES_DATABASE_BACKEND=postgres",
            "-e", "ION_OF_NOTES_MEDIA_BACKEND=shared",
            "-e", "ION_OF_NOTES_REALTIME_BACKEND=shared",
            "-e", "ION_OF_NOTES_WORKER_BACKEND=shared",
            "-e", f"ION_OF_NOTES_POSTGRES_URL=postgres://postgres:{password}@{pg}:5432/{database}",
            "-e", f"ION_OF_NOTES_REDIS_URL=redis://{redis}:6379",
            "-e", f"ION_OF_NOTES_OWNER_PASSWORD={owner_password}",
            args.previous_image, "--serve", "0.0.0.0:8787",
        ])
        deadline = time.time() + 20
        state = ""
        while time.time() < deadline:
            state = docker("inspect", "-f", "{{.State.Status}}", old_guard, check=False).stdout.decode().strip()
            if state == "exited":
                break
            time.sleep(0.3)
        if state != "exited":
            fail(f"old v{previous_schema} image did not exit against schema {current_schema}")
        old_exit = int(docker("inspect", "-f", "{{.State.ExitCode}}", old_guard).stdout.decode().strip())
        old_logs = (docker("logs", old_guard, check=False).stderr + docker("logs", old_guard, check=False).stdout).decode(errors="replace")
        expected_guard = f"database schema version {current_schema} is newer than supported version {previous_schema}"
        if old_exit == 0 or expected_guard not in old_logs:
            fail(f"old v{previous_schema} image compatibility guard failed: exit {old_exit} logs {old_logs}")
        note(f"old-image-rejects-schema-{current_schema}",
             f"old v{previous_schema} image refused migrated schema {current_schema}: {' '.join(old_logs.split())}")

        summary_path.mkdir(parents=True, exist_ok=True)
        (summary_path / "next-a.log").write_bytes(docker("logs", node_a, check=False).stderr)
        (summary_path / "next-b.log").write_bytes(docker("logs", node_b, check=False).stderr)
        (summary_path / "old-guard.log").write_text(old_logs)
        summary = {
            "status": "passed",
            "recorded_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "previous_ref": args.previous_ref,
            "previous_revision": previous_revision,
            "previous_image": args.previous_image,
            "previous_image_id": previous_image_id,
            "next_image": args.next_image,
            "next_image_id": next_image_id,
            "current_head_revision": current_revision,
            "working_tree_dirty": dirty,
            "postgres_version": pg_version,
            "redis_version": redis_version,
            "schema_before": previous_schema,
            "schema_after": current_schema,
            "page_id": page_id,
            "legacy_media_id": old_media_id,
            "legacy_media_sha256": old_hash,
            "schema_after_media_id": new_media_id,
            "schema_after_media_sha256": new_hash,
            "old_after_migration_media_id": old_after_media_id,
            "old_after_migration_media_sha256": old_after_hash,
            "legacy_publication_id": "rolling-legacy-publication",
            "legacy_publication_sequence": legacy_seq,
            "late_legacy_publication_sequence": late_seq,
            "scenarios": scenarios,
        }
        summary_file.write_text(json.dumps(summary, indent=2))
        print("ROLLING MIGRATION SMOKE PASSED")
        return 0
    except Failure as error:
        print(f"ROLLING MIGRATION SMOKE FAILED: {error}", file=sys.stderr)
        return 1
    finally:
        for name in containers:
            docker("rm", "-f", name, check=False)
        docker("network", "rm", network, check=False)
        if worktree_added:
            run(["git", "worktree", "remove", "--force", str(worktree)], cwd=ROOT)
            if worktree.exists():
                import shutil
                shutil.rmtree(worktree, ignore_errors=True)
        if built_previous:
            docker("image", "rm", args.previous_image, check=False)
        if built_next:
            docker("image", "rm", args.next_image, check=False)


if __name__ == "__main__":
    raise SystemExit(main())
