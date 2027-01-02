#!/usr/bin/env python3
"""Independent multi-node container rehearsal (spec 473).

Python engine behind scripts/bash/smoke-multi-node.sh; mirrors the PowerShell
counterpart in scripts/powershell/smoke-multi-node.ps1. Requires Docker and
removes containers, network and volumes on exit.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import random
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


class Failure(RuntimeError):
    pass


def docker(*args: str, check: bool = True, input_bytes: bytes | None = None) -> subprocess.CompletedProcess:
    result = subprocess.run(["docker", *args], input=input_bytes, capture_output=True, check=False)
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


def invoke_json(method: str, url: str, token: str = "", body=None, versioned: bool = False,
                timeout: float = 30.0):
    status, raw = request(method, url, token=token, body=body, versioned=versioned, timeout=timeout)
    try:
        parsed = json.loads(raw.decode()) if raw else None
    except json.JSONDecodeError:
        parsed = None
    return status, raw, parsed


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--image", default="ion-of-notes-server:multi-local")
    parser.add_argument("--postgres-image", default="postgres:16-alpine")
    parser.add_argument("--redis-image", default="redis:7-alpine")
    parser.add_argument("--timeout", type=int, default=120)
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()

    suffix = uuid.uuid4().hex[:8]
    network = f"ion-mn-net-{suffix}"
    pg = f"ion-mn-pg-{suffix}"
    pg_restored = f"ion-mn-pg-restore-{suffix}"
    redis = f"ion-mn-redis-{suffix}"
    node_a = f"ion-mn-a-{suffix}"
    node_b = f"ion-mn-b-{suffix}"
    node_a2 = f"ion-mn-a2-{suffix}"
    node_b2 = f"ion-mn-b2-{suffix}"
    content = f"ion-mn-content-{suffix}"
    content_restored = f"ion-mn-content-restore-{suffix}"
    backup = f"ion-mn-backup-{suffix}"
    image = args.image
    image_next = f"{image}-next"
    password = "multi-smoke-password"
    owner_password = "multi-owner-secret"
    owner_email = "owner@workspace.local"
    database = "ion_multi"
    port_a = random.randrange(28000, 30000)
    port_b = port_a + 1
    base_a = f"http://127.0.0.1:{port_a}"
    base_b = f"http://127.0.0.1:{port_b}"
    summary_path = ROOT / "target" / "multi-node"
    summary_file = summary_path / "summary.json"
    containers: list[str] = []
    scenarios: dict[str, str] = {}

    def fail(message: str):
        raise Failure(message)

    def note(name: str, value: str = "passed"):
        scenarios[name] = value
        print(f"[{name}] {value}", flush=True)

    def wait_container(name: str, command: list[str], seconds: int):
        end = time.time() + seconds
        while time.time() < end:
            if docker("exec", name, *command, check=False).returncode == 0:
                return
            time.sleep(0.5)
        fail(f"{name} did not become ready")

    def wait_http(url: str, seconds: int) -> tuple[int, bytes]:
        end = time.time() + seconds
        last = (0, b"")
        while time.time() < end:
            try:
                status, body = request("GET", url, timeout=5)
                last = (status, body)
                if status == 200:
                    return status, body
            except Exception as error:  # noqa: BLE001
                last = (0, str(error).encode())
            time.sleep(0.5)
        fail(f"{url} did not become ready: {last[0]} {last[1][:200]!r}")

    def start_tracked(name: str, docker_args: list[str]):
        result = docker("run", "-d", "--name", name, *docker_args)
        if result.returncode != 0:
            fail(f"could not start container {name}")
        if name not in containers:
            containers.append(name)

    def start_node(name: str, node_id: str, port: int, pg_host: str, content_volume: str, server_image: str):
        env_args = [
            "-e", "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
            "-e", f"ION_OF_NOTES_NODE_ID={node_id}",
            "-e", "ION_OF_NOTES_DATABASE_BACKEND=postgres",
            "-e", "ION_OF_NOTES_MEDIA_BACKEND=shared",
            "-e", "ION_OF_NOTES_REALTIME_BACKEND=shared",
            "-e", "ION_OF_NOTES_WORKER_BACKEND=shared",
            "-e", "ION_OF_NOTES_SHARED_CONTENT_DIR=/shared-content",
            "-e", f"ION_OF_NOTES_POSTGRES_URL=postgres://postgres:{password}@{pg_host}:5432/{database}",
            "-e", f"ION_OF_NOTES_REDIS_URL=redis://{redis}:6379",
            "-e", f"ION_OF_NOTES_OWNER_PASSWORD={owner_password}",
            "-e", "ION_OF_NOTES_CLUSTER_MAINTENANCE_INTERVAL_SECS=1",
            "-e", "ION_OF_NOTES_WEBHOOK_INTERVAL_SECS=1",
            "-e", "ION_OF_NOTES_CLUSTER_LEASE_TTL_MS=2000",
        ]
        run_args = ["--network", network, "-p", f"127.0.0.1:{port}:8787",
                    "-v", f"{content_volume}:/shared-content", *env_args,
                    server_image, "--serve", "0.0.0.0:8787"]
        start_tracked(name, run_args)

    def login(base: str, password_value: str) -> str:
        status, raw, parsed = invoke_json("POST", f"{base}/api/v2/auth/login",
                                          body={"email": owner_email, "password": password_value}, versioned=True)
        if status != 200:
            fail(f"login failed: {status} {raw.decode(errors='replace')}")
        return parsed["data"]["token"]

    def assert_startup_fails(label: str, environment: dict[str, str]):
        name = f"ion-mn-fail-{label}-{suffix}"
        docker_args = ["--network", network, "-v", f"{content}:/shared-content"]
        for key, value in environment.items():
            docker_args += ["-e", f"{key}={value}"]
        docker_args += [image, "--serve", "0.0.0.0:8787"]
        start_tracked(name, docker_args)
        deadline = time.time() + 20
        state = ""
        while time.time() < deadline:
            state = docker("inspect", "-f", "{{.State.Status}}", name, check=False).stdout.decode().strip()
            if state == "exited":
                break
            time.sleep(0.3)
        if state != "exited":
            fail(f"startup validation '{label}' did not exit (status {state})")
        exit_code = int(docker("inspect", "-f", "{{.State.ExitCode}}", name).stdout.decode().strip())
        logs = " ".join(docker("logs", name, check=False).stderr.decode(errors="replace").split())
        if exit_code == 0:
            fail(f"startup validation '{label}' exited successfully: {logs}")
        note(f"startup-rejects-{label}", f"exit {exit_code}: {logs}")

    def db_scalar(pg_host: str, sql: str) -> str:
        result = docker("exec", pg_host, "psql", "-U", "postgres", "-d", database, "-t", "-A", "-c", sql)
        if result.returncode != 0:
            fail(f"psql query failed: {sql}")
        return result.stdout.decode().splitlines()[0].strip()

    def db_exec(pg_host: str, sql: str):
        result = docker(
            "exec", pg_host, "psql", "-U", "postgres", "-d", database,
            "-v", "ON_ERROR_STOP=1", "-c", sql
        )
        if result.returncode != 0:
            fail(f"psql execute failed: {sql}")

    def wait_db_value(description: str, pg_host: str, sql: str, predicate,
                      seconds: int = 30) -> str:
        deadline = time.time() + seconds
        last = ""
        while time.time() < deadline:
            try:
                last = db_scalar(pg_host, sql)
            except Failure:
                last = ""
            if predicate(last):
                return last
            time.sleep(0.3)
        fail(f"{description} did not recover: {last!r}")

    def backup_cluster(label: str, pg_host: str, content_volume: str):
        dump_name = f"{label}.sql"
        content_name = f"{label}-content.tgz"
        docker("run", "--rm", "--network", network, "--user", "0", "-v", f"{backup}:/backup",
               "-e", f"PGPASSWORD={password}", "--entrypoint", "sh", args.postgres_image,
               "-c", f"pg_dump -h {pg_host} -U postgres -d {database} -f /backup/{dump_name}")
        docker("run", "--rm", "--user", "0", "-v", f"{content_volume}:/content:ro", "-v", f"{backup}:/backup",
               "--entrypoint", "tar", args.postgres_image, "czf", f"/backup/{content_name}", "-C", "/content", ".")
        sizes = docker("run", "--rm", "--user", "0", "-v", f"{backup}:/backup", "--entrypoint", "stat",
                       args.postgres_image, "-c", "%n:%s", f"/backup/{dump_name}", f"/backup/{content_name}")
        note(f"backup-{label}", ", ".join(sizes.stdout.decode().splitlines()))

    video_length = 2_500_000
    video = bytearray(os.urandom(video_length))
    header = bytes([0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6f, 0x6d,
                    0x00, 0x00, 0x02, 0x00, 0x69, 0x73, 0x6f, 0x6d, 0x69, 0x73, 0x6f, 0x32])
    video[:len(header)] = header
    video_bytes = bytes(video)

    try:
        docker("network", "create", network)
        for volume in (content, content_restored, backup):
            docker("volume", "create", volume)
        if not args.skip_build:
            docker("build", "--build-arg", "ION_SERVER_FEATURES=external", "-t", image, ".")
        image_id = docker("image", "inspect", "-f", "{{.Id}}", image).stdout.decode().strip()
        docker("tag", image, image_next)
        docker("run", "--rm", "--user", "0", "--entrypoint", "chown", "-v", f"{content}:/content",
               image, "-R", "10001:10001", "/content")
        start_tracked(pg, ["--network", network, "-e", f"POSTGRES_PASSWORD={password}",
                           "-e", f"POSTGRES_DB={database}", args.postgres_image])
        start_tracked(redis, ["--network", network, args.redis_image])
        wait_container(pg, ["pg_isready", "-h", "127.0.0.1", "-U", "postgres"], args.timeout)
        wait_container(redis, ["redis-cli", "ping"], args.timeout)
        pg_version = db_scalar(pg, "SHOW server_version")
        redis_info = docker("exec", redis, "redis-cli", "INFO", "server").stdout.decode()
        redis_version = next((line.strip() for line in redis_info.splitlines() if "redis_version" in line), "")
        note("services", f"PostgreSQL {pg_version}, {redis_version}")

        base_env = {
            "ION_OF_NOTES_DEPLOYMENT_MODE": "multi-node-self-hosted",
            "ION_OF_NOTES_DATABASE_BACKEND": "postgres",
            "ION_OF_NOTES_MEDIA_BACKEND": "shared",
            "ION_OF_NOTES_REALTIME_BACKEND": "shared",
            "ION_OF_NOTES_WORKER_BACKEND": "shared",
            "ION_OF_NOTES_SHARED_CONTENT_DIR": "/shared-content",
            "ION_OF_NOTES_POSTGRES_URL": f"postgres://postgres:{password}@{pg}:5432/{database}",
            "ION_OF_NOTES_REDIS_URL": f"redis://{redis}:6379",
            "ION_OF_NOTES_OWNER_PASSWORD": owner_password,
            "ION_OF_NOTES_NODE_ID": "fail-node",
        }
        missing_node = {k: v for k, v in base_env.items() if k != "ION_OF_NOTES_NODE_ID"}
        assert_startup_fails("missing-node-id", missing_node)
        missing_redis = {k: v for k, v in base_env.items() if k != "ION_OF_NOTES_REDIS_URL"}
        assert_startup_fails("missing-redis-url", missing_redis)
        local_media = dict(base_env)
        local_media["ION_OF_NOTES_MEDIA_BACKEND"] = "local"
        assert_startup_fails("local-media", local_media)

        start_node(node_a, "node-a", port_a, pg, content, image)
        wait_http(f"{base_a}/ready", args.timeout)
        start_node(node_b, "node-b", port_b, pg, content, image)
        wait_http(f"{base_b}/ready", args.timeout)
        note("startup-two-nodes", f"ready on ports {port_a}/{port_b}")

        token = login(base_a, owner_password)
        status, raw, _ = invoke_json("GET", f"{base_b}/api/pages", token)
        if status != 200:
            fail(f"node B rejected node A session: {status} {raw[:200]!r}")
        status, raw, _ = invoke_json("POST", f"{base_a}/api/v2/auth/logout", token, versioned=True)
        if status != 200:
            fail(f"logout failed: {status} {raw[:200]!r}")
        status, raw, _ = invoke_json("GET", f"{base_b}/api/pages", token)
        if status != 401:
            fail(f"node B accepted revoked session: {status}")
        token = login(base_b, owner_password)
        note("cross-node-auth", "node A session used on B, revoke on A rejected on B")

        status, raw, parsed = invoke_json("POST", f"{base_a}/api/pages", token,
                                          {"title": "From node A", "icon": "A", "parent": None})
        if status != 201:
            fail(f"create page on A failed: {status} {raw[:200]!r}")
        page = parsed["data"]
        page_id = page["id"]
        status, raw, parsed = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if status != 200 or parsed["data"]["title"] != "From node A":
            fail(f"node B did not read page created on A: {status} {raw[:200]!r}")
        edited = parsed["data"]
        edited["title"] = "Edited on node B"
        status, raw, _ = invoke_json("PATCH", f"{base_b}/api/pages/{page_id}", token, edited)
        if status != 200:
            fail(f"edit page on B failed: {status} {raw[:200]!r}")
        status, raw, parsed = invoke_json("GET", f"{base_a}/api/pages/{page_id}", token)
        if parsed["data"]["title"] != "Edited on node B":
            fail(f"node A did not read edit from B: {status} {raw[:200]!r}")
        note("cross-node-pages", "create on A, edit on B, read exact title on A")

        status, raw, _ = invoke_json("POST", f"{base_b}/api/v2/crdt/sync", token, {"page_id": "p-home"}, versioned=True)
        if status != 200:
            fail(f"node B CRDT seed failed: {status} {raw[:200]!r}")
        status, raw, parsed = invoke_json("GET", f"{base_a}/api/pages/p-home", token)
        home_data = parsed["data"]
        home_data["title"] = "REST changed without origin"
        status, raw, _ = invoke_json("PATCH", f"{base_a}/api/v2/pages/p-home", token, home_data, versioned=True)
        if status != 200:
            fail(f"v2 page replacement on A failed: {status} {raw[:200]!r}")
        status_a, raw_a, sync_a = invoke_json("POST", f"{base_a}/api/v2/crdt/sync", token,
                                              {"page_id": "p-home", "state_vector": None}, versioned=True)
        status_b, raw_b, sync_b = invoke_json("POST", f"{base_b}/api/v2/crdt/sync", token,
                                              {"page_id": "p-home", "state_vector": None}, versioned=True)
        if status_a != 200 or status_b != 200:
            fail(f"CRDT sync after REST replacement failed: {status_a}/{status_b}")
        if sync_a["data"]["state_vector"] != sync_b["data"]["state_vector"]:
            fail("CRDT state vectors diverged after REST replacement")
        note("authoritative-crdt-replacement", "REST replacement on A converged with B-seeded document")

        status, raw = request("POST", f"{base_a}/api/v2/media/video?page_id=p-home", token=token,
                              data=video_bytes, content_type="video/mp4")
        if status != 201:
            fail(f"video upload failed: {status} {raw.decode(errors='replace')}")
        upload_id = json.loads(raw)["data"]["id"]
        status, raw, _ = invoke_json("GET", f"{base_b}/api/v2/workspace", token, versioned=True)
        if status != 200:
            fail("node B workspace sync failed")
        range_start = 1_048_576
        range_end = range_start + 4095
        status, range_bytes = request("GET", f"{base_b}/api/v2/media/blob/{upload_id}", token=token,
                                      range_header=f"bytes={range_start}-{range_end}")
        if status != 206 or len(range_bytes) != 4096:
            fail(f"node B range read failed: {status} {len(range_bytes)}")
        if range_bytes != video_bytes[range_start:range_start + 4096]:
            fail("range byte mismatch")
        status, full_bytes = request("GET", f"{base_b}/api/v2/media/blob/{upload_id}", token=token)
        if status != 200 or full_bytes != video_bytes:
            fail(f"node B full media read failed: {status} {len(full_bytes)}")
        video_hash = hashlib.sha256(video_bytes).hexdigest()
        stored_files = docker("run", "--rm", "--user", "0", "-v", f"{content}:/content:ro",
                              "--entrypoint", "sh", args.postgres_image,
                              "-c", "find /content -type f | wc -l").stdout.decode().strip()
        note("bounded-media-range",
             f"2.5 MiB upload on A, 206 range and full bytes on B, digest {video_hash}, files {stored_files}")

        backup_cluster("first", pg, content)
        docker("stop", node_a, node_b)
        start_tracked(pg_restored, ["--network", network, "-e", f"POSTGRES_PASSWORD={password}",
                                    "-e", f"POSTGRES_DB={database}", args.postgres_image])
        wait_container(pg_restored, ["pg_isready", "-h", "127.0.0.1", "-U", "postgres"], args.timeout)
        result = docker("run", "--rm", "--network", network, "--user", "0", "-v", f"{backup}:/backup",
                        "-e", f"PGPASSWORD={password}", "--entrypoint", "psql", args.postgres_image,
                        "-h", pg_restored, "-U", "postgres", "-d", database, "-v", "ON_ERROR_STOP=1",
                        "-f", "/backup/first.sql", check=False)
        if result.returncode != 0:
            fail(f"database restore failed: {result.stderr.decode(errors='replace')}")
        docker("run", "--rm", "--user", "0", "--entrypoint", "chown", "-v", f"{content_restored}:/content",
               image, "-R", "10001:10001", "/content")
        docker("run", "--rm", "--user", "0", "-v", f"{content_restored}:/content", "-v", f"{backup}:/backup",
               "--entrypoint", "tar", args.postgres_image, "xzf", "/backup/first-content.tgz", "-C", "/content")
        docker("run", "--rm", "--user", "0", "--entrypoint", "chown", "-v", f"{content_restored}:/content",
               image, "-R", "10001:10001", "/content")
        docker("rm", "-f", node_a, node_b)
        start_node(node_a, "node-a", port_a, pg_restored, content_restored, image)
        wait_http(f"{base_a}/ready", args.timeout)
        start_node(node_b, "node-b", port_b, pg_restored, content_restored, image)
        wait_http(f"{base_b}/ready", args.timeout)
        token = login(base_a, owner_password)
        status, raw, parsed = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if status != 200 or parsed["data"]["title"] != "Edited on node B":
            fail(f"restored page mismatch: {status} {raw[:200]!r}")
        status, range_bytes = request("GET", f"{base_b}/api/v2/media/blob/{upload_id}", token=token,
                                      range_header=f"bytes={range_start}-{range_end}")
        if status != 206 or range_bytes != video_bytes[range_start:range_start + 4096]:
            fail(f"restored media range failed: {status} {len(range_bytes)}")
        post_recovery = parsed["data"]
        post_recovery["title"] = "After restore edit"
        status, raw, _ = invoke_json("PATCH", f"{base_a}/api/pages/{page_id}", token, post_recovery)
        if status != 200:
            fail(f"post-recovery edit failed: {status}")
        status, raw, parsed_b = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if parsed_b["data"]["title"] != "After restore edit":
            fail("post-recovery cross-node read failed")
        note("backup-restore",
             "fresh PostgreSQL/content restored page, media range and post-recovery edit across nodes")

        docker("stop", node_a, node_b)
        backup_cluster("second", pg_restored, content_restored)
        docker("start", node_a, node_b)
        wait_http(f"{base_a}/ready", args.timeout)
        wait_http(f"{base_b}/ready", args.timeout)
        token = login(base_a, owner_password)
        status, raw, second_read = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if second_read["data"]["title"] != "After restore edit":
            fail("second restart lost post-recovery edit")
        note("second-backup-restart", "second backup captured, restart preserved post-recovery edit")

        docker("stop", redis)
        ready_down = False
        deadline = time.time() + 20
        while time.time() < deadline:
            status, _ = request("GET", f"{base_a}/ready", timeout=5)
            if status == 503:
                ready_down = True
                break
            time.sleep(0.3)
        if not ready_down:
            fail("Redis outage did not make /ready fail closed")
        docker("start", redis)
        wait_container(redis, ["redis-cli", "ping"], args.timeout)
        wait_http(f"{base_a}/ready", args.timeout)
        note("redis-outage", "readiness returned 503 while Redis stopped and recovered after restart")

        docker("stop", node_b)
        while_down = second_read["data"]
        while_down["title"] = "Edited while node B stopped"
        status, raw, _ = invoke_json("PATCH", f"{base_a}/api/pages/{page_id}", token, while_down)
        if status != 200:
            fail(f"write on A while B stopped failed: {status}")
        docker("start", node_b)
        wait_http(f"{base_b}/ready", args.timeout)
        status, raw, recovered_b = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if recovered_b["data"]["title"] != "Edited while node B stopped":
            fail("restarted node B did not recover edit from A")
        note("node-restart", "write on A while B stopped recovered after B restart")

        workspace_id = db_scalar(pg_restored, "SELECT workspace_id FROM cluster_event_sequences LIMIT 1")
        next_seq = int(db_scalar(
            pg_restored,
            f"SELECT COALESCE(MAX(last_seq),0)+1 FROM cluster_event_sequences WHERE workspace_id='{workspace_id}'"))
        sql = (
            f"BEGIN; UPDATE cluster_event_sequences SET last_seq = {next_seq} WHERE workspace_id = '{workspace_id}'; "
            "INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json) "
            f"VALUES ('{workspace_id}', {next_seq}, NULL, "
            "'{\"kind\":\"crdt_update\",\"node_id\":\"node-x\",\"page_id\":\"p-home\",\"update\":\"!!!\"}'); COMMIT;"
        )
        docker("exec", pg_restored, "psql", "-U", "postgres", "-d", database,
               "-v", "ON_ERROR_STOP=1", "-c", sql)
        time.sleep(1.5)
        status, raw, _ = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if status != 200:
            time.sleep(1.5)
            status, raw, _ = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if status != 200:
            fail(f"node B did not recover from malformed cluster event: {status} {raw[:200]!r}")
        log_b = docker("logs", node_b, check=False).stderr.decode(errors="replace") + \
            docker("logs", node_b, check=False).stdout.decode(errors="replace")
        if not any(token_text in log_b for token_text in ("InvalidEvent", "invalid cluster event", "cluster event pull failed")):
            fail("node B logs do not show malformed event handling")
        note("malformed-event", "invalid CRDT event triggered reset recovery and node B resumed reads")

        docker("stop", pg_restored)
        api_down = False
        deadline = time.time() + 20
        while time.time() < deadline:
            status, raw, _ = invoke_json("GET", f"{base_a}/api/v2/workspace", token, versioned=True)
            if status == 503:
                api_down = True
                break
            time.sleep(0.3)
        if not api_down:
            fail("PostgreSQL outage did not fail closed with 503")
        status, _ = request("GET", f"{base_a}/ready", timeout=10)
        if status != 503:
            fail(f"PostgreSQL outage did not make /ready return 503 (got {status})")
        docker("start", pg_restored)
        wait_container(pg_restored, ["pg_isready", "-h", "127.0.0.1", "-U", "postgres"], args.timeout)
        wait_http(f"{base_a}/ready", args.timeout)
        wait_http(f"{base_b}/ready", args.timeout)
        token = login(base_a, owner_password)
        status, raw, after_db = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if status != 200 or after_db["data"]["title"] != "Edited while node B stopped":
            fail(f"cluster did not recover page after PostgreSQL restart: {status} {raw[:200]!r}")
        note("postgres-outage",
             "API and readiness returned 503, then recovered with pooled connection replacement")

        # Periodic maintenance recovers a durable deferred ownership cleanup
        # and prunes an expired publication identity while protecting pending
        # work. The nodes were started with a 1-second maintenance interval.
        db_exec(pg_restored, """
            INSERT INTO cluster_workspace_leases
                (workspace_id, owner, token, expires_at_ms, revision)
            VALUES ('maintenance-recovery-ws', 'dead-node', 'dead-token', 1, 0)
            ON CONFLICT (workspace_id) DO UPDATE SET
                owner = EXCLUDED.owner, token = EXCLUDED.token,
                expires_at_ms = 1, revision = 0;
            INSERT INTO cluster_deferred_ownership_cleanups
                (workspace_id, node_id, token, recorded_at_ms)
            VALUES ('maintenance-recovery-ws', 'dead-node', 'dead-token', 1)
            ON CONFLICT (workspace_id, token) DO NOTHING;
            INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
            VALUES ('maintenance-recovery-ws', 'expired-publication', 1, 1)
            ON CONFLICT (workspace_id, publication_id) DO NOTHING;
        """)
        wait_db_value(
            "deferred ownership cleanup",
            pg_restored,
            "SELECT owner || '|' || token || '|' || expires_at_ms FROM cluster_workspace_leases "
            "WHERE workspace_id = 'maintenance-recovery-ws'",
            lambda value: value == "||0",
        )
        wait_db_value(
            "durable deferred cleanup deletion",
            pg_restored,
            "SELECT COUNT(*) FROM cluster_deferred_ownership_cleanups "
            "WHERE workspace_id = 'maintenance-recovery-ws'",
            lambda value: value == "0",
        )
        wait_db_value(
            "expired publication identity prune",
            pg_restored,
            "SELECT COUNT(*) FROM cluster_event_publications "
            "WHERE workspace_id = 'maintenance-recovery-ws' "
            "AND publication_id = 'expired-publication'",
            lambda value: value == "0",
        )
        note("maintenance-recovery",
             "periodic maintenance cleared a deferred workspace-lease cleanup and pruned an expired publication identity")

        # An expired webhook worker lease left by a stopped node is claimed by
        # a live node with a newer fence generation.
        webhook_job = f"webhooks:{workspace_id}"
        db_exec(pg_restored, f"""
            INSERT INTO cluster_worker_leases
                (job_id, owner, generation, renewal_revision, expires_at_ms)
            VALUES ('{webhook_job}', 'dead-worker', 42, 9, 1)
            ON CONFLICT (job_id) DO UPDATE SET
                owner = 'dead-worker', generation = 42,
                renewal_revision = 9, expires_at_ms = 1;
        """)
        recovered_generation = wait_db_value(
            "worker lease takeover",
            pg_restored,
            f"SELECT generation FROM cluster_worker_leases WHERE job_id = '{webhook_job}'",
            lambda value: value.isdigit() and int(value) > 42,
        )
        recovered_owner = db_scalar(
            pg_restored,
            f"SELECT owner FROM cluster_worker_leases WHERE job_id = '{webhook_job}'",
        )
        if recovered_owner == "dead-worker":
            fail("dead worker still owns the webhook lease")
        note("worker-recovery",
             f"expired webhook worker lease reclaimed with generation {recovered_generation} (owner {recovered_owner or 'released'})")

        rolling = after_db["data"]
        rolling["title"] = "Written during rolling B"
        status, raw, _ = invoke_json("PATCH", f"{base_a}/api/pages/{page_id}", token, rolling)
        if status != 200:
            fail("write during rolling B replacement failed")
        docker("stop", node_b)
        docker("rm", node_b)
        start_node(node_b2, "node-b", port_b, pg_restored, content_restored, image_next)
        wait_http(f"{base_b}/ready", args.timeout)
        status, raw, after_replace_b = invoke_json("GET", f"{base_b}/api/pages/{page_id}", token)
        if after_replace_b["data"]["title"] != "Written during rolling B":
            fail("replacement node B did not read write during replacement")
        replace_edit = after_replace_b["data"]
        replace_edit["title"] = "Edited on replacement B"
        status, raw, _ = invoke_json("PATCH", f"{base_b}/api/pages/{page_id}", token, replace_edit)
        if status != 200:
            fail("write on replacement node B failed")
        status, raw, check_a = invoke_json("GET", f"{base_a}/api/pages/{page_id}", token)
        if check_a["data"]["title"] != "Edited on replacement B":
            fail("node A did not see replacement B edit")
        docker("stop", node_a)
        docker("rm", node_a)
        start_node(node_a2, "node-a", port_a, pg_restored, content_restored, image_next)
        wait_http(f"{base_a}/ready", args.timeout)
        status, raw, check_a2 = invoke_json("GET", f"{base_a}/api/pages/{page_id}", token)
        if check_a2["data"]["title"] != "Edited on replacement B":
            fail("replacement node A did not read final page")
        note("rolling-replacement", "replaced node B then node A with reloaded image; acknowledged edits survived")

        # Prolonged full-cluster outage: acknowledged write, both nodes,
        # PostgreSQL and Redis are stopped longer than the configured 2-second
        # lease TTL, then all services restart. Maintenance and worker recovery
        # must resume and the acknowledged data must survive.
        prolonged_page = check_a2["data"]
        prolonged_page["title"] = "Acknowledged before prolonged outage"
        status, raw, _ = invoke_json(
            "PATCH", f"{base_a}/api/pages/{page_id}", token, prolonged_page
        )
        if status != 200:
            fail(f"pre-outage write failed: {status} {raw[:200]!r}")
        db_exec(pg_restored, f"""
            INSERT INTO cluster_workspace_leases
                (workspace_id, owner, token, expires_at_ms, revision)
            VALUES ('prolonged-outage-ws', 'dead-node', 'dead-token', 1, 0)
            ON CONFLICT (workspace_id) DO UPDATE SET
                owner = EXCLUDED.owner, token = EXCLUDED.token,
                expires_at_ms = 1, revision = 0;
            INSERT INTO cluster_deferred_ownership_cleanups
                (workspace_id, node_id, token, recorded_at_ms)
            VALUES ('prolonged-outage-ws', 'dead-node', 'dead-token', 1)
            ON CONFLICT (workspace_id, token) DO NOTHING;
            INSERT INTO cluster_event_publications
                (workspace_id, publication_id, seq, recorded_at_ms)
            VALUES ('prolonged-outage-ws', 'prolonged-expired', 1, 1)
            ON CONFLICT (workspace_id, publication_id) DO NOTHING;
            INSERT INTO cluster_worker_leases
                (job_id, owner, generation, renewal_revision, expires_at_ms)
            VALUES ('{webhook_job}', 'dead-worker', 100, 5, 1)
            ON CONFLICT (job_id) DO UPDATE SET
                owner = 'dead-worker', generation = 100,
                renewal_revision = 5, expires_at_ms = 1;
        """)
        outage_seconds = 4
        docker("stop", node_a2, node_b2, pg_restored, redis)
        time.sleep(outage_seconds)
        docker("start", redis)
        wait_container(redis, ["redis-cli", "ping"], args.timeout)
        docker("start", pg_restored)
        wait_container(pg_restored, ["pg_isready", "-h", "127.0.0.1", "-U", "postgres"], args.timeout)
        docker("start", node_a2, node_b2)
        wait_http(f"{base_a}/ready", args.timeout)
        wait_http(f"{base_b}/ready", args.timeout)
        token = login(base_a, owner_password)
        status, raw, after_outage = invoke_json(
            "GET", f"{base_b}/api/pages/{page_id}", token
        )
        if status != 200 or after_outage["data"]["title"] != "Acknowledged before prolonged outage":
            fail(f"prolonged outage lost acknowledged edit: {status} {raw[:200]!r}")
        after_outage_edit = after_outage["data"]
        after_outage_edit["title"] = "Written after prolonged outage"
        status, raw, _ = invoke_json(
            "PATCH", f"{base_b}/api/pages/{page_id}", token, after_outage_edit
        )
        if status != 200:
            fail(f"post-outage write failed: {status} {raw[:200]!r}")
        status, raw, after_outage_a = invoke_json(
            "GET", f"{base_a}/api/pages/{page_id}", token
        )
        if status != 200 or after_outage_a["data"]["title"] != "Written after prolonged outage":
            fail("post-outage cross-node read failed")
        wait_db_value(
            "prolonged outage deferred cleanup",
            pg_restored,
            "SELECT COUNT(*) FROM cluster_deferred_ownership_cleanups "
            "WHERE workspace_id = 'prolonged-outage-ws'",
            lambda value: value == "0",
        )
        wait_db_value(
            "prolonged outage publication prune",
            pg_restored,
            "SELECT COUNT(*) FROM cluster_event_publications "
            "WHERE workspace_id = 'prolonged-outage-ws' "
            "AND publication_id = 'prolonged-expired'",
            lambda value: value == "0",
        )
        wait_db_value(
            "prolonged outage worker takeover",
            pg_restored,
            f"SELECT generation FROM cluster_worker_leases WHERE job_id = '{webhook_job}'",
            lambda value: value.isdigit() and int(value) > 100,
        )
        note("prolonged-outage",
             f"both nodes, PostgreSQL and Redis stopped for {outage_seconds}s; acknowledged edit and post-outage write survived, maintenance and worker leases recovered")

        summary_path.mkdir(parents=True, exist_ok=True)
        (summary_path / "node-a.log").write_bytes(docker("logs", node_a2, check=False).stderr + docker("logs", node_a2, check=False).stdout)
        (summary_path / "node-b.log").write_bytes(docker("logs", node_b2, check=False).stderr + docker("logs", node_b2, check=False).stdout)
        summary = {
            "status": "passed",
            "recorded_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "image": image,
            "image_id": image_id,
            "postgres_version": pg_version,
            "redis_version": redis_version,
            "node_a_port": port_a,
            "node_b_port": port_b,
            "workspace_id": workspace_id,
            "maintenance_interval_secs": 1,
            "lease_ttl_ms": 2000,
            "prolonged_outage_seconds": 4,
            "page_id": page_id,
            "media_id": upload_id,
            "media_sha256": video_hash,
            "scenarios": scenarios,
        }
        summary_file.write_text(json.dumps(summary, indent=2))
        print("MULTI-NODE SMOKE PASSED")
        return 0
    except Failure as error:
        print(f"MULTI-NODE SMOKE FAILED: {error}", file=sys.stderr)
        return 1
    finally:
        for name in containers:
            docker("rm", "-f", name, check=False)
        docker("network", "rm", network, check=False)
        for volume in (content, content_restored, backup):
            docker("volume", "rm", volume, check=False)
        docker("image", "rm", image_next, check=False)


if __name__ == "__main__":
    raise SystemExit(main())
