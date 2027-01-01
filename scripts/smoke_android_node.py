#!/usr/bin/env python3
"""Linux + Android multi-node rehearsal over shared PostgreSQL and Redis (spec 0677).

Python engine behind scripts/bash/smoke-android-node.sh and
scripts/powershell/smoke-android-node.ps1. Starts disposable PostgreSQL and
Redis containers on loopback, a Linux server node, and a pushed Android server
node bridged with `adb reverse`, then exercises cross-node auth, pages, CRDT,
media, and single-node outage/recovery. Requires Docker and a connected Android
device; removes containers, processes, forwards and reverse tunnels on exit.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import platform
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


class Failure(RuntimeError):
    pass


def run(command: list[str], check: bool = False, env: dict[str, str] | None = None,
        input_bytes: bytes | None = None, cwd: Path | None = None) -> subprocess.CompletedProcess:
    result = subprocess.run(command, capture_output=True, input=input_bytes, env=env, cwd=cwd)
    if check and result.returncode != 0:
        raise Failure(f"{' '.join(command)} failed: {result.stderr.decode(errors='replace').strip()}")
    return result


def docker(*args: str, check: bool = True) -> subprocess.CompletedProcess:
    result = run(["docker", *args])
    if check and result.returncode != 0:
        raise Failure(f"docker {' '.join(args)} failed: {result.stderr.decode(errors='replace').strip()}")
    return result


def free_port() -> int:
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    return port


def request(method: str, url: str, token: str = "", body=None, versioned: bool = False,
            data: bytes | None = None, content_type: str | None = None, range_header: str = "",
            timeout: float = 20.0) -> tuple[int, bytes]:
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


def probe_status(url: str, timeout: float = 2.0) -> int:
    try:
        return request("GET", url, timeout=timeout)[0]
    except Exception:  # noqa: BLE001
        return 0


def invoke_json(method: str, url: str, token: str = "", body=None, versioned: bool = False,
                timeout: float = 20.0):
    status, raw = request(method, url, token=token, body=body, versioned=versioned, timeout=timeout)
    try:
        parsed = json.loads(raw.decode()) if raw else None
    except json.JSONDecodeError:
        parsed = None
    return status, raw, parsed


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--serial", default="")
    parser.add_argument("--linux-binary", default="")
    parser.add_argument("--android-binary", default="")
    parser.add_argument("--profile", choices=["debug", "release"], default="debug")
    parser.add_argument("--postgres-image", default="postgres:16-bookworm")
    parser.add_argument("--redis-image", default="redis:7-alpine")
    parser.add_argument("--timeout", type=int, default=90)
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--output", default="target/android-node")
    args = parser.parse_args()

    sdk = Path(os.environ.get("ANDROID_SDK_ROOT") or os.environ.get("ANDROID_HOME") or Path.home() / "Android" / "Sdk")
    adb = os.environ.get("ADB") or (str(sdk / "platform-tools" / "adb") if (sdk / "platform-tools" / "adb").exists() else shutil.which("adb"))
    if not adb or not Path(adb).exists():
        print("Android node smoke failed: adb not found (install platform-tools or set ADB)", file=sys.stderr)
        return 1
    serial = args.serial
    if not serial:
        devices = run([adb, "devices"]).stdout.decode().splitlines()[1:]
        for line in devices:
            parts = line.split()
            if len(parts) >= 2 and parts[1] == "device":
                serial = parts[0]
                break
    if not serial:
        print("Android node smoke failed: no connected ADB device in 'device' state", file=sys.stderr)
        return 1

    profile = args.profile
    linux_binary = Path(args.linux_binary) if args.linux_binary else ROOT / "target" / profile / "ion-of-notes-server"
    android_binary = Path(args.android_binary) if args.android_binary else ROOT / "target" / "aarch64-linux-android" / profile / "ion-of-notes-server"
    if not args.skip_build:
        flags = ["--release"] if profile == "release" else []
        print(f"== build Linux server ({profile}, postgres+redis) ==", flush=True)
        run(["cargo", "build", "--locked", *flags, "--no-default-features", "--features", "native-tray,postgres,redis",
             "--bin", "ion-of-notes-server"], check=True, cwd=ROOT)
        linux_binary = ROOT / "target" / profile / "ion-of-notes-server"
        print(f"== build Android server ({profile}, aarch64-linux-android, postgres+redis) ==", flush=True)
        ndk = os.environ.get("ANDROID_NDK_HOME", "")
        if not ndk and (sdk / "ndk").exists():
            ndk_dirs = sorted(p for p in (sdk / "ndk").iterdir() if p.is_dir())
            if ndk_dirs:
                ndk = str(ndk_dirs[-1])
        if not ndk:
            raise Failure("Android NDK not found; set ANDROID_NDK_HOME")
        prebuilt = next((sdk / "ndk").glob("**/toolchains/llvm/prebuilt/*/bin")) if False else None
        prebuilt_bin = next((Path(ndk) / "toolchains" / "llvm" / "prebuilt").glob("*/bin"), None)
        if prebuilt_bin is None:
            raise Failure("NDK LLVM toolchain not found")
        ext = "" if (prebuilt_bin / "llvm-ar").exists() else ".exe"
        clang = prebuilt_bin / f"aarch64-linux-android24-clang{ext}"
        clangxx = prebuilt_bin / f"aarch64-linux-android24-clang++{ext}"
        ar = prebuilt_bin / f"llvm-ar{ext}"
        env = dict(os.environ)
        env.update({
            "ANDROID_NDK_HOME": ndk,
            "ANDROID_NDK_ROOT": ndk,
            "CC_aarch64_linux_android": str(clang),
            "CXX_aarch64_linux_android": str(clangxx),
            "AR_aarch64_linux_android": str(ar),
            "CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER": str(clang),
        })
        run(["cargo", "build", "--locked", *flags, "--no-default-features", "--features", "postgres,redis",
             "--bin", "ion-of-notes-server", "--target", "aarch64-linux-android"], check=True, env=env, cwd=ROOT)
        android_binary = ROOT / "target" / "aarch64-linux-android" / profile / "ion-of-notes-server"
    linux_binary = linux_binary if linux_binary.is_absolute() else ROOT / linux_binary
    android_binary = android_binary if android_binary.is_absolute() else ROOT / android_binary
    if not linux_binary.exists():
        print(f"Android node smoke failed: Linux server binary missing: {linux_binary}", file=sys.stderr)
        return 1
    if not android_binary.exists():
        print(f"Android node smoke failed: Android server binary missing: {android_binary}", file=sys.stderr)
        return 1

    output = Path(args.output)
    if not output.is_absolute():
        output = ROOT / output
    output.mkdir(parents=True, exist_ok=True)
    suffix = uuid.uuid4().hex[:8]
    pg = f"ion-an-pg-{suffix}"
    redis = f"ion-an-redis-{suffix}"
    network = None
    pg_port = free_port()
    redis_port = free_port()
    linux_port = free_port()
    android_host_port = free_port()
    password = "multi-smoke-password"
    owner_password = "multi-owner-secret"
    owner_email = "owner@workspace.local"
    database = "ion_multi"
    remote_bin = "/data/local/tmp/ion-of-notes-server-node"
    remote_log = "/data/local/tmp/ion-of-notes-server-node.log"
    remote_data = "/data/local/tmp/ion-android-node-data"
    linux_data = Path(tempfile.mkdtemp(prefix="ion-linux-node-data-"))
    linux_log = output / "linux-node.log"
    android_log = output / "android-node.log"
    linux_logs: list[Path] = []
    android_logs: list[Path] = []
    linux_start_count = 0
    android_start_count = 0
    linux_rate_env: dict[str, str] = {}
    android_rate_vars: list[str] = []
    remote_log = "/data/local/tmp/ion-of-notes-server-node.log"
    linux_proc: subprocess.Popen | None = None
    android_launcher: subprocess.Popen | None = None
    android_pid = ""
    scenarios: dict[str, str] = {}
    cleanup_tunnels = False
    created_containers: list[str] = []

    def fail(message: str):
        raise Failure(message)

    def note(name: str, value: str = "passed"):
        scenarios[name] = value
        print(f"[{name}] {value}", flush=True)

    def adb_shell(*command: str) -> subprocess.CompletedProcess:
        return run([adb, "-s", serial, "shell", *command])

    def wait_http(url: str, seconds: int, label: str):
        end = time.time() + seconds
        last = ""
        while time.time() < end:
            try:
                status, body = request("GET", url, timeout=3)
                last = f"{status} {body[:200]!r}"
                if status == 200:
                    return
            except Exception as error:  # noqa: BLE001
                last = str(error)
            time.sleep(0.5)
        fail(f"{label} did not become ready: {last}")

    def wait_container(name: str, command: list[str], seconds: int):
        end = time.time() + seconds
        while time.time() < end:
            if docker("exec", name, *command, check=False).returncode == 0:
                return
            time.sleep(0.5)
        fail(f"{name} did not become ready")

    linux_env = {key: value for key, value in os.environ.items() if not key.startswith("ION_OF_NOTES_")}
    linux_env.update({
        "ION_OF_NOTES_OWNER_PASSWORD": owner_password,
        "ION_OF_NOTES_DEPLOYMENT_MODE": "multi-node-self-hosted",
        "ION_OF_NOTES_NODE_ID": "node-linux",
        "ION_OF_NOTES_DATABASE_BACKEND": "postgres",
        "ION_OF_NOTES_MEDIA_BACKEND": "shared",
        "ION_OF_NOTES_REALTIME_BACKEND": "shared",
        "ION_OF_NOTES_WORKER_BACKEND": "shared",
        "ION_OF_NOTES_POSTGRES_URL": f"postgres://postgres:{password}@127.0.0.1:{pg_port}/{database}",
        "ION_OF_NOTES_REDIS_URL": f"redis://127.0.0.1:{redis_port}",
        "ION_OF_NOTES_DATA_DIR": str(linux_data),
        "RUST_BACKTRACE": "1",
    })

    def start_linux_node():
        nonlocal linux_proc, linux_log, linux_start_count
        linux_start_count += 1
        linux_log = output / f"linux-node-{linux_start_count}.log"
        linux_logs.append(linux_log)
        log = open(linux_log, "wb")
        run_env = {**linux_env, **linux_rate_env}
        linux_proc = subprocess.Popen(
            [str(linux_binary), "--serve", f"127.0.0.1:{linux_port}"],
            env=run_env, stdout=log, stderr=subprocess.STDOUT, cwd=str(ROOT))
        log.close()
        wait_http(f"http://127.0.0.1:{linux_port}/ready", args.timeout, "Linux node")

    def stop_linux_node():
        nonlocal linux_proc
        if linux_proc and linux_proc.poll() is None:
            linux_proc.terminate()
            try:
                linux_proc.wait(timeout=8)
            except subprocess.TimeoutExpired:
                linux_proc.kill()
                linux_proc.wait(timeout=5)
        linux_proc = None

    def android_server_pids() -> list[str]:
        output = adb_shell("pidof", "ion-of-notes-server-node").stdout.decode()
        return [part for part in output.split() if part.isdigit()]

    def kill_stale_android_servers():
        old_pid_file = adb_shell("cat", "/data/local/tmp/ion-android-node.pid").stdout.decode().strip()
        pids = set(android_server_pids())
        if old_pid_file.isdigit():
            pids.add(old_pid_file)
        for pid in pids:
            adb_shell("kill", "-9", pid)
        if pids:
            end = time.time() + 4
            while time.time() < end and android_server_pids():
                time.sleep(0.2)

    def start_android_node() -> str:
        nonlocal android_launcher, remote_log, android_start_count
        android_start_count += 1
        remote_log = f"/data/local/tmp/ion-of-notes-server-node-{android_start_count}.log"
        kill_stale_android_servers()
        advertiser(f"tcp:{pg_port}", f"tcp:{pg_port}")
        advertiser(f"tcp:{redis_port}", f"tcp:{redis_port}")
        adb_forward = run([adb, "-s", serial, "forward", f"tcp:{android_host_port}", "tcp:8787"])
        if adb_forward.returncode != 0:
            fail(f"adb forward failed: {adb_forward.stderr.decode(errors='replace')}")
        vars_text = " ".join([
            f"ION_OF_NOTES_OWNER_PASSWORD={owner_password}",
            "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
            "ION_OF_NOTES_NODE_ID=node-android",
            "ION_OF_NOTES_DATABASE_BACKEND=postgres",
            "ION_OF_NOTES_MEDIA_BACKEND=shared",
            "ION_OF_NOTES_REALTIME_BACKEND=shared",
            "ION_OF_NOTES_WORKER_BACKEND=shared",
            f"ION_OF_NOTES_POSTGRES_URL=postgres://postgres:{password}@127.0.0.1:{pg_port}/{database}",
            f"ION_OF_NOTES_REDIS_URL=redis://127.0.0.1:{redis_port}",
            f"ION_OF_NOTES_DATA_DIR={remote_data}",
            *android_rate_vars,
        ])
        # Keep an interactive adb shell alive so Android does not wait on the
        # background server's pseudo-terminal; record the process id in a file.
        launcher = subprocess.Popen(
            [adb, "-s", serial, "shell"],
            stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True)
        commands = (
            "cd /data/local/tmp\n"
            f"mkdir -p {remote_data}\n"
            f"nohup env {vars_text} {remote_bin} --serve 127.0.0.1:8787 > {remote_log} 2>&1 < /dev/null &\n"
            "echo $! > /data/local/tmp/ion-android-node.pid\n"
        )
        assert launcher.stdin is not None
        launcher.stdin.write(commands)
        launcher.stdin.flush()
        pid = ""
        end = time.time() + 8
        while time.time() < end:
            candidate = adb_shell("cat", "/data/local/tmp/ion-android-node.pid").stdout.decode().strip()
            if candidate.isdigit():
                pid = candidate
                break
            time.sleep(0.2)
        if not pid:
            remote_text = adb_shell("cat", remote_log).stdout.decode(errors="replace")
            fail(f"could not start Android server; log={remote_text}")
        android_launcher = launcher
        wait_http(f"http://127.0.0.1:{android_host_port}/ready", args.timeout, "Android node")
        return pid

    def advertiser(remote: str, local: str):
        result = run([adb, "-s", serial, "reverse", remote, local])
        if result.returncode != 0:
            fail(f"adb reverse {remote} {local} failed: {result.stderr.decode(errors='replace')}")

    def stop_android_node(pid: str):
        nonlocal android_launcher
        if pid:
            adb_shell("kill", pid)
            end = time.time() + 8
            while time.time() < end:
                alive = adb_shell("test", "-d", f"/proc/{pid}").returncode == 0
                if not alive:
                    break
                time.sleep(0.2)
            if adb_shell("test", "-d", f"/proc/{pid}").returncode == 0:
                adb_shell("kill", "-9", pid)
                time.sleep(0.5)
        if android_launcher is not None:
            try:
                if android_launcher.stdin:
                    android_launcher.stdin.close()
                android_launcher.terminate()
                android_launcher.wait(timeout=3)
            except Exception:
                android_launcher.kill()
            android_launcher = None

    def pull_android_logs():
        nonlocal android_log
        for index in range(1, android_start_count + 1):
            path = output / f"android-node-{index}.log"
            try:
                path.write_bytes(adb_shell(
                    "cat", f"/data/local/tmp/ion-of-notes-server-node-{index}.log").stdout)
                if path not in android_logs:
                    android_logs.append(path)
            except Exception:
                pass
        if android_logs:
            android_log = android_logs[-1]
            try:
                (output / "android-node.log").write_bytes(android_log.read_bytes())
            except Exception:
                pass

    def assert_logs_have_no_panics():
        for path in [*linux_logs, *android_logs]:
            if not path.exists():
                continue
            text = path.read_text(errors="replace")
            if "panicked at" in text or "Cannot start a runtime from within a runtime" in text:
                fail(f"panic detected in preserved node log {path}")

    def login(base: str) -> str:
        status, raw, parsed = invoke_json("POST", f"{base}/api/v2/auth/login",
                                          body={"email": owner_email, "password": owner_password}, versioned=True)
        if status != 200:
            fail(f"login failed on {base}: {status} {raw.decode(errors='replace')}")
        return parsed["data"]["token"]

    try:
        adb_shell("input", "keyevent", "KEYCODE_WAKEUP")
        docker("run", "-d", "--name", pg, "-e", f"POSTGRES_PASSWORD={password}", "-e", f"POSTGRES_DB={database}",
               "-p", f"127.0.0.1:{pg_port}:5432", args.postgres_image)
        created_containers.append(pg)
        docker("run", "-d", "--name", redis, "-p", f"127.0.0.1:{redis_port}:6379", args.redis_image)
        created_containers.append(redis)
        wait_container(pg, ["pg_isready", "-U", "postgres"], args.timeout)
        wait_container(redis, ["redis-cli", "ping"], args.timeout)
        note("services", f"PostgreSQL {args.postgres_image} on {pg_port}, Redis {args.redis_image} on {redis_port}")

        pushed = run([adb, "-s", serial, "push", str(android_binary), remote_bin])
        if pushed.returncode != 0:
            fail(f"adb push failed: {pushed.stderr.decode(errors='replace')}")
        adb_shell("chmod", "755", remote_bin)
        adb_shell("rm", "-rf", remote_data)
        cleanup_tunnels = True

        start_linux_node()
        android_pid = start_android_node()
        linux_base = f"http://127.0.0.1:{linux_port}"
        android_base = f"http://127.0.0.1:{android_host_port}"
        note("startup-two-nodes",
             f"Linux node {linux_port} (node-linux) and Android node forwarded {android_host_port} (node-android) ready; "
             "PostgreSQL content store (no shared filesystem mount)")

        token = login(linux_base)
        status, raw, _ = invoke_json("GET", f"{android_base}/api/pages", token)
        if status != 200:
            fail(f"Android node rejected Linux session: {status} {raw[:200]!r}")
        status, raw, _ = invoke_json("POST", f"{linux_base}/api/v2/auth/logout", token, versioned=True)
        if status != 200:
            fail(f"logout failed: {status}")
        status, raw, _ = invoke_json("GET", f"{android_base}/api/pages", token)
        if status != 401:
            fail(f"Android node accepted revoked session: {status}")
        token = login(android_base)
        status, raw, _ = invoke_json("GET", f"{linux_base}/api/pages", token)
        if status != 200:
            fail(f"Linux node rejected Android session: {status}")
        note("cross-node-auth", "Linux session used on Android, logout revoked on both, Android session used on Linux")

        status, raw, parsed = invoke_json("POST", f"{linux_base}/api/pages", token,
                                          {"title": "From Linux node", "icon": "L", "parent": None})
        if status != 201:
            fail(f"create page on Linux failed: {status} {raw[:200]!r}")
        page_id = parsed["data"]["id"]
        status, raw, parsed = invoke_json("GET", f"{android_base}/api/pages/{page_id}", token)
        if status != 200 or parsed["data"]["title"] != "From Linux node":
            fail(f"Android node did not read Linux page: {status} {raw[:200]!r}")
        edited = parsed["data"]
        edited["title"] = "Edited on Android node"
        status, raw, _ = invoke_json("PATCH", f"{android_base}/api/pages/{page_id}", token, edited)
        if status != 200:
            fail(f"edit page on Android failed: {status} {raw[:200]!r}")
        status, raw, parsed = invoke_json("GET", f"{linux_base}/api/pages/{page_id}", token)
        if status != 200 or parsed["data"]["title"] != "Edited on Android node":
            fail(f"Linux node did not read Android edit: {status} {raw[:200]!r}")
        note("cross-node-pages", "create on Linux, edit on Android, read exact title on Linux")

        redis_keys = docker("exec", redis, "redis-cli", "--scan", "--pattern", "ion:rate:*").stdout.decode().splitlines()
        if not redis_keys:
            fail("Redis shared rate-limit keys were not written by the two-node requests")
        note("redis-shared-rate-store",
             f"Redis contains {len(redis_keys)} shared ion:rate:* keys while Linux and Android nodes serve the same session")

        status, raw, _ = invoke_json("POST", f"{android_base}/api/v2/crdt/sync", token, {"page_id": "p-home"}, versioned=True)
        if status != 200:
            fail(f"Android CRDT seed failed: {status} {raw[:200]!r}")
        status, raw, parsed = invoke_json("GET", f"{linux_base}/api/pages/p-home", token)
        home = parsed["data"]
        home["title"] = "CRDT across Linux and Android"
        status, raw, _ = invoke_json("PATCH", f"{linux_base}/api/v2/pages/p-home", token, home, versioned=True)
        if status != 200:
            fail(f"Linux v2 page replacement failed: {status}")
        status_a, raw_a, sync_a = invoke_json("POST", f"{linux_base}/api/v2/crdt/sync", token,
                                              {"page_id": "p-home", "state_vector": None}, versioned=True)
        status_b, raw_b, sync_b = invoke_json("POST", f"{android_base}/api/v2/crdt/sync", token,
                                              {"page_id": "p-home", "state_vector": None}, versioned=True)
        if status_a != 200 or status_b != 200:
            fail(f"CRDT sync failed: {status_a}/{status_b}")
        if sync_a["data"]["state_vector"] != sync_b["data"]["state_vector"]:
            fail("CRDT state vectors diverged between Linux and Android nodes")
        note("cross-node-crdt", "Android-seeded CRDT converged with Linux REST replacement")

        video_length = 512 * 1024
        video = bytearray(os.urandom(video_length))
        header = bytes([0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6f, 0x6d,
                        0x00, 0x00, 0x02, 0x00, 0x69, 0x73, 0x6f, 0x6d, 0x69, 0x73, 0x6f, 0x32])
        video[:len(header)] = header
        video_bytes = bytes(video)
        status, raw = request("POST", f"{linux_base}/api/v2/media/video?page_id=p-home", token=token,
                              data=video_bytes, content_type="video/mp4")
        if status != 201:
            fail(f"video upload on Linux failed: {status} {raw.decode(errors='replace')}")
        upload_id = json.loads(raw)["data"]["id"]
        status, raw, _ = invoke_json("GET", f"{android_base}/api/v2/workspace", token, versioned=True)
        if status != 200:
            fail("Android workspace sync failed")
        status, full = request("GET", f"{android_base}/api/v2/media/blob/{upload_id}", token=token)
        if status != 200 or full != video_bytes:
            fail(f"Android node full media read failed: {status} {len(full)}")
        status, ranged = request("GET", f"{android_base}/api/v2/media/blob/{upload_id}", token=token,
                                 range_header="bytes=17-4112")
        if status != 206 or ranged != video_bytes[17:4113]:
            fail(f"Android node media range failed: {status} {len(ranged)}")
        video_hash = hashlib.sha256(video_bytes).hexdigest()
        rows = docker("exec", pg, "psql", "-U", "postgres", "-d", database, "-t", "-A", "-c",
                      f"SELECT COUNT(*) FROM cluster_content_objects WHERE upload_id='{upload_id}'").stdout.decode().strip()
        if rows != "1":
            fail(f"PostgreSQL content row missing for upload {upload_id}: {rows}")
        note("cross-node-media",
             f"512 KiB upload on Linux read byte-exact (full+206 range) on Android via PostgreSQL content row; sha256 {video_hash}")

        stop_android_node(android_pid)
        android_pid = ""
        if probe_status(f"http://127.0.0.1:{android_host_port}/ready") == 200:
            fail("Android node still reports ready after stop")
        if probe_status(f"{linux_base}/ready") != 200:
            fail("Linux node stopped serving when Android node went offline")
        offline_edit = parsed["data"] if False else None
        status, raw, parsed = invoke_json("GET", f"{linux_base}/api/pages/{page_id}", token)
        offline = parsed["data"]
        offline["title"] = "Written while Android node offline"
        status, raw, _ = invoke_json("PATCH", f"{linux_base}/api/pages/{page_id}", token, offline)
        if status != 200:
            fail(f"write while Android offline failed: {status}")
        note("android-offline-linux-serves", "Android node stopped; Linux node stayed ready and accepted a write")

        android_pid = start_android_node()
        status, raw, parsed = invoke_json("GET", f"{android_base}/api/pages/{page_id}", token)
        if status != 200 or parsed["data"]["title"] != "Written while Android node offline":
            fail(f"restarted Android node missed offline write: {status} {raw[:200]!r}")
        note("android-restart-recovery", "Android node restarted and read the write acknowledged during its outage")

        stop_linux_node()
        if probe_status(f"{linux_base}/ready") == 200:
            fail("Linux node still reports ready after stop")
        if probe_status(f"{android_base}/ready") != 200:
            fail("Android node stopped serving when Linux node went offline")
        status, raw, parsed = invoke_json("GET", f"{android_base}/api/pages/{page_id}", token)
        if status != 200:
            fail(f"Android read while Linux offline failed: {status}")
        offline = parsed["data"]
        offline["title"] = "Written while Linux node offline"
        status, raw, _ = invoke_json("PATCH", f"{android_base}/api/pages/{page_id}", token, offline)
        if status != 200:
            fail(f"write while Linux offline failed: {status}")
        note("linux-offline-android-serves", "Linux node stopped; Android node stayed ready and accepted a write")

        start_linux_node()
        status, raw, parsed = invoke_json("GET", f"{linux_base}/api/pages/{page_id}", token)
        if status != 200 or parsed["data"]["title"] != "Written while Linux node offline":
            fail(f"restarted Linux node missed Android write: {status} {raw[:200]!r}")
        token = login(linux_base)
        status, raw, restored = invoke_json("GET", f"{android_base}/api/pages/{page_id}", token)
        if status != 200 or restored["data"]["title"] != "Written while Linux node offline":
            fail("cross-node state diverged after restart")
        note("linux-restart-recovery", "Linux node restarted and both nodes returned the Android acknowledged write")
        note("client-endpoint-failover",
             "both endpoints share workspace/session/media/CRDT; with one node offline only the surviving endpoint answers, "
             "matching the client failover pool behavior tested in tests/remote.rs")

        # Shared Redis workspace quota: configure both nodes with a 10-request
        # workspace budget in a short fixed window. Six Linux + four Android
        # requests succeed; the next request on either node receives HTTP 429;
        # the following fixed window resets the shared counter.
        stop_android_node(android_pid)
        android_pid = ""
        stop_linux_node()
        linux_rate_env.update({
            "ION_OF_NOTES_RATE_LIMIT_CONNECTION": "100",
            "ION_OF_NOTES_RATE_LIMIT_WORKSPACE": "10",
            "ION_OF_NOTES_RATE_LIMIT_WINDOW_SECS": "6",
        })
        android_rate_vars[:] = [
            "ION_OF_NOTES_RATE_LIMIT_CONNECTION=100",
            "ION_OF_NOTES_RATE_LIMIT_WORKSPACE=10",
            "ION_OF_NOTES_RATE_LIMIT_WINDOW_SECS=6",
        ]
        start_linux_node()
        android_pid = start_android_node()
        for key in docker("exec", redis, "redis-cli", "--scan", "--pattern", "ion:rate:*").stdout.decode().splitlines():
            if key:
                docker("exec", redis, "redis-cli", "DEL", key)
        # Align just after a fixed-window boundary so the 12-request sequence
        # stays inside one six-second window without timing flake.
        time.sleep(6 - (time.time() % 6) + 0.15)
        quota_allowed = 0
        for _ in range(6):
            status, raw, _ = invoke_json("GET", f"{linux_base}/api/v2/workspace", token, versioned=True)
            if status != 200:
                fail(f"Linux quota request unexpectedly failed: {status} {raw[:200]!r}")
            quota_allowed += 1
        for _ in range(4):
            status, raw, _ = invoke_json("GET", f"{android_base}/api/v2/workspace", token, versioned=True)
            if status != 200:
                fail(f"Android quota request unexpectedly failed: {status} {raw[:200]!r}")
            quota_allowed += 1
        denied_linux_status, denied_linux_raw, denied_linux = invoke_json(
            "GET", f"{linux_base}/api/v2/workspace", token, versioned=True)
        denied_android_status, denied_android_raw, denied_android = invoke_json(
            "GET", f"{android_base}/api/v2/workspace", token, versioned=True)
        if denied_linux_status != 429 or denied_android_status != 429:
            fail(f"shared quota did not deny both nodes: {denied_linux_status}/{denied_android_status}")
        if (denied_linux or {}).get("error", {}).get("code") != "rate_limited" and b"rate_limited" not in denied_linux_raw:
            fail(f"Linux quota error was not rate_limited: {denied_linux_raw[:200]!r}")
        if b"rate_limited" not in denied_android_raw:
            fail(f"Android quota error was not rate_limited: {denied_android_raw[:200]!r}")
        reset_deadline = time.time() + 10
        reset_linux = reset_android = 0
        while time.time() < reset_deadline:
            reset_linux = invoke_json("GET", f"{linux_base}/api/v2/workspace", token, versioned=True)[0]
            res = invoke_json("GET", f"{android_base}/api/v2/workspace", token, versioned=True)[0]
            reset_android = res
            if reset_linux == 200 and reset_android == 200:
                break
            time.sleep(0.25)
        if reset_linux != 200 or reset_android != 200:
            fail(f"shared quota did not reset: {reset_linux}/{reset_android}")
        note("redis-shared-quota",
             "per-workspace limit 10 in shared Redis: 6 Linux + 4 Android requests accepted, "
             "next request on each node returned 429 rate_limited, following window reset accepted both")

        pull_android_logs()
        assert_logs_have_no_panics()
        summary = {
            "status": "passed",
            "recorded_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
            "host_os": platform.platform(),
            "device_serial": serial,
            "device_model": adb_shell("getprop", "ro.product.model").stdout.decode().strip(),
            "android_api": adb_shell("getprop", "ro.build.version.sdk").stdout.decode().strip(),
            "linux_node_port": linux_port,
            "android_node_forwarded_port": android_host_port,
            "postgres_port": pg_port,
            "redis_port": redis_port,
            "page_id": page_id,
            "media_id": upload_id,
            "media_sha256": video_hash,
            "linux_binary": str(linux_binary),
            "linux_binary_sha256": hashlib.sha256(linux_binary.read_bytes()).hexdigest(),
            "android_binary": str(android_binary),
            "android_binary_sha256": hashlib.sha256(android_binary.read_bytes()).hexdigest(),
            "logs": {
                "linux": str(linux_log),
                "android": str(android_log),
                "linux_runs": [str(path) for path in linux_logs],
                "android_runs": [str(path) for path in android_logs],
            },
            "scenarios": scenarios,
        }
        (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
        print("LINUX + ANDROID MULTI-NODE SMOKE PASSED")
        return 0
    except Failure as error:
        print(f"LINUX + ANDROID MULTI-NODE SMOKE FAILED: {error}", file=sys.stderr)
        try:
            for path in linux_logs:
                if path.exists():
                    print(f"--- linux node log {path} ---\n" + path.read_text(errors="replace")[-4000:], file=sys.stderr)
            pull_android_logs()
            for path in android_logs:
                if path.exists():
                    print(f"--- android node log {path} ---\n" + path.read_text(errors="replace")[-4000:], file=sys.stderr)
        except Exception:
            pass
        return 1
    finally:
        try:
            if android_pid:
                stop_android_node(android_pid)
        except Exception:
            pass
        try:
            if cleanup_tunnels or android_pid:
                kill_stale_android_servers()
        except Exception:
            pass
        if cleanup_tunnels:
            for tunnel in (f"tcp:{pg_port}", f"tcp:{redis_port}"):
                run([adb, "-s", serial, "reverse", "--remove", tunnel])
            run([adb, "-s", serial, "forward", "--remove", f"tcp:{android_host_port}"])
            adb_shell("rm", "-rf", remote_data, remote_bin, "/data/local/tmp/ion-android-node.pid")
        stop_linux_node()
        for container in created_containers:
            docker("rm", "-f", container, check=False)
        shutil.rmtree(linux_data, ignore_errors=True)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Failure as exc:
        print(f"LINUX + ANDROID MULTI-NODE SMOKE FAILED: {exc}", file=sys.stderr)
        raise SystemExit(1)
