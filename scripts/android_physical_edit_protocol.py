#!/usr/bin/env python3
"""Physical Android edit, recovery and conflict protocol (R33, spec 0854).

Drives a USB-connected physical Android device with ADB, Android OCR
(`tesseract`) and the on-device accessibility tree:

1. Clean-installs the built APK and completes first-run local setup.
2. Starts a disposable self-hosted Linux server on 127.0.0.1:8787, bridges it
   with `adb reverse`, signs in from the Android UI and relaunches to verify the
   remembered server session.
3. Edits the Home text block through the real IME, immediately force-stops the
   app, relaunches and verifies the pending edit persisted on the server and is
   rendered again.
4. Repeats with Home/background + resume.
5. Removes the ADB reverse tunnel, makes an offline tablet edit, performs a
   non-overlapping concurrent server edit, restores the tunnel and verifies
   the offline update retries and both edits merge on server and UI.

The script records screenshots, OCR text, server log and `summary.json` under
the output directory. It never prints or stores the device serial in public
summary fields; keep raw ADB diagnostics private.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import select
import shutil
import socket
import threading
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.request
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


class Failure(RuntimeError):
    pass


def run(command: list[str], *, capture: bool = True, env: dict[str, str] | None = None):
    return subprocess.run(
        command,
        capture_output=capture,
        text=True,
        encoding="utf-8",
        errors="replace",
        env=env,
    )


def decode_png(path: Path) -> tuple[int, int, list[bytes]]:
    """Decode an 8-bit RGB/RGBA non-interlaced PNG without third-party libs."""
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise Failure(f"not a PNG screenshot: {path}")
    pos = 8
    idat = bytearray()
    width = height = color_type = bit_depth = None
    while pos + 8 <= len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        kind = data[pos + 4 : pos + 8]
        chunk = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, bit_depth, color_type, _comp, _filter, interlace = struct.unpack(
                ">IIBBBBB", chunk
            )
            if bit_depth != 8 or interlace != 0 or color_type not in (2, 6):
                raise Failure("unsupported screenshot PNG format")
        elif kind == b"IDAT":
            idat.extend(chunk)
        elif kind == b"IEND":
            break
    if not width or not height:
        raise Failure("screenshot PNG missing IHDR")
    bpp = 4 if color_type == 6 else 3
    stride = width * bpp
    raw = zlib.decompress(bytes(idat))
    rows: list[bytes] = []
    previous = bytearray(stride)
    offset = 0
    for _ in range(height):
        filter_type = raw[offset]
        offset += 1
        line = bytearray(raw[offset : offset + stride])
        offset += stride
        if filter_type == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 255
        elif filter_type == 2:
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 255
        elif filter_type == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 255
        elif filter_type == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = previous[i]
                c = previous[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa = abs(p - a)
                pb = abs(p - b)
                pc = abs(p - c)
                predictor = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + predictor) & 255
        elif filter_type != 0:
            raise Failure(f"unsupported PNG filter {filter_type}")
        rows.append(bytes(line))
        previous = line
    return width, height, rows


def is_blue(pixel: bytes) -> bool:
    return pixel[2] > pixel[0] + 30 and pixel[2] > 80


def blue_button_box(path: Path, y0: int = 250, y1: int = 1000) -> tuple[int, int, int, int]:
    """Return the largest filled blue button rectangle in the screenshot."""
    width, height, rows = decode_png(path)
    x0 = min(400, max(0, width // 5))
    x1 = min(width, max(x0, width - 320))
    runs: list[list[tuple[int, list[int]]]] = []
    current: list[tuple[int, list[int]]] = []
    for y in range(max(0, y0), min(height, y1)):
        row = rows[y]
        hits = []
        for x in range(x0, x1):
            p = row[x * (4 if len(row) == width * 4 else 3) :][:3]
            if is_blue(p):
                hits.append(x)
        if len(hits) >= 40:
            current.append((y, hits))
        else:
            if current:
                runs.append(current)
                current = []
    if current:
        runs.append(current)
    if not runs:
        raise Failure("could not locate a primary blue button")
    best = max(runs, key=len)
    ys = [y for y, _ in best]
    xs = [x for _, hits in best for x in hits]
    return min(xs), min(ys), max(xs), max(ys)


def ocr_tokens(path: Path) -> list[dict]:
    result = run(["tesseract", str(path), "stdout", "tsv"])
    tokens = []
    for line in result.stdout.splitlines()[1:]:
        parts = line.split("\t")
        if len(parts) < 12 or not parts[11].strip():
            continue
        tokens.append(
            {
                "text": parts[11].strip(),
                "x": int(parts[6]),
                "y": int(parts[7]),
                "w": int(parts[8]),
                "h": int(parts[9]),
            }
        )
    return tokens


class TcpProxy:
    """Controllable loopback TCP proxy used to make the tablet offline.

    The Android client always talks to 127.0.0.1:8787 through `adb reverse`.
    The disposable workspace server listens on a separate internal loopback
    port, so the test host can keep editing it through the API while the proxy
    is stopped and the tablet's existing connections are reset.
    """

    def __init__(self, listen_port: int, target_port: int):
        self.listen_port = listen_port
        self.target_port = target_port
        self.listener: socket.socket | None = None
        self.running = False
        self.thread: threading.Thread | None = None
        self.lock = threading.Lock()
        self.sockets: set[socket.socket] = set()

    def start(self):
        listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind(("127.0.0.1", self.listen_port))
        listener.listen(32)
        listener.settimeout(0.2)
        self.listener = listener
        self.running = True
        self.thread = threading.Thread(target=self._accept_loop, daemon=True)
        self.thread.start()

    def _accept_loop(self):
        while self.running and self.listener is not None:
            try:
                client, _ = self.listener.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            threading.Thread(target=self._bridge, args=(client,), daemon=True).start()

    def _track(self, sock: socket.socket):
        with self.lock:
            self.sockets.add(sock)

    def _untrack(self, *socks: socket.socket):
        with self.lock:
            for sock in socks:
                self.sockets.discard(sock)
            for sock in socks:
                try:
                    sock.close()
                except OSError:
                    pass

    def _bridge(self, client: socket.socket):
        upstream = None
        try:
            upstream = socket.create_connection(("127.0.0.1", self.target_port), timeout=5)
            upstream.settimeout(None)
            client.settimeout(None)
            self._track(client)
            self._track(upstream)
            while self.running:
                readable, _, _ = select.select([client, upstream], [], [], 0.2)
                if not readable:
                    continue
                for source in readable:
                    target = upstream if source is client else client
                    data = source.recv(65536)
                    if not data:
                        return
                    target.sendall(data)
        except OSError:
            pass
        finally:
            if upstream is not None:
                self._untrack(client, upstream)
            else:
                self._untrack(client)

    def stop(self):
        self.running = False
        if self.listener is not None:
            try:
                self.listener.close()
            except OSError:
                pass
            self.listener = None
        with self.lock:
            sockets = list(self.sockets)
            self.sockets.clear()
        for sock in sockets:
            try:
                sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            try:
                sock.close()
            except OSError:
                pass
        if self.thread is not None:
            self.thread.join(timeout=2)
            self.thread = None


class Adb:
    def __init__(self, adb: str, serial: str):
        self.adb = adb
        self.serial = serial

    def cmd(self, *args: str):
        return run([self.adb, "-s", self.serial, *args])

    def shell(self, *args: str):
        return run([self.adb, "-s", self.serial, "shell", *args])

    def tap(self, x: int, y: int):
        self.shell("input", "tap", str(x), str(y))
        time.sleep(0.5)

    def keyevent(self, key: str):
        self.shell("input", "keyevent", key)
        time.sleep(0.4)

    def text(self, value: str):
        self.shell("input", "text", value)
        time.sleep(0.6)

    def ime_shown(self) -> bool:
        return "mInputShown=true" in self.shell("dumpsys", "input_method").stdout

    def wait_ime(self, shown: bool, timeout: float = 3.0) -> bool:
        deadline = time.time() + timeout
        while time.time() < deadline:
            if self.ime_shown() == shown:
                return True
            time.sleep(0.2)
        return self.ime_shown() == shown

    def hide_ime(self):
        if self.ime_shown():
            self.keyevent("KEYCODE_BACK")
        for _ in range(3):
            if not self.ime_shown():
                return
            self.keyevent("KEYCODE_BACK")

    def screenshot(self, path: Path) -> Path:
        result = subprocess.run(
            [self.adb, "-s", self.serial, "exec-out", "screencap", "-p"],
            capture_output=True,
        )
        if result.returncode != 0 or len(result.stdout) < 4096:
            raise Failure(f"failed to capture screenshot {path.name}")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(result.stdout)
        return path

    def ui_xml(self) -> str:
        self.shell("uiautomator", "dump", "/sdcard/r33-ui.xml")
        return self.shell("cat", "/sdcard/r33-ui.xml").stdout

    def force_stop(self):
        self.shell("am", "force-stop", "com.ionofnotes.app")
        time.sleep(0.8)

    def launch(self, settle: float = 3.0):
        result = self.shell(
            "am", "start", "-W", "-n", "com.ionofnotes.app/com.ionofnotes.app.IonActivity"
        )
        if "Status: ok" not in result.stdout:
            raise Failure(f"activity launch failed: {result.stdout} {result.stderr}")
        time.sleep(settle)

    def reverse_add(self, port: int):
        result = run([self.adb, "-s", self.serial, "reverse", f"tcp:{port}", f"tcp:{port}"])
        if result.returncode != 0:
            raise Failure(f"adb reverse failed: {result.stderr}")

    def reverse_remove(self, port: int):
        run([self.adb, "-s", self.serial, "reverse", "--remove", f"tcp:{port}"])


class Server:
    def __init__(self, binary: Path, output: Path, password: str, port: int = 8787):
        self.binary = binary
        self.output = output
        self.password = password
        self.port = port
        self.process: subprocess.Popen | None = None
        self.database = output / "physical-server.sqlite3"
        self.log_path = output / "server.log"

    def start(self):
        for path in [self.database, Path(str(self.database) + "-wal"), Path(str(self.database) + "-shm")]:
            path.unlink(missing_ok=True)
        log = self.log_path.open("w")
        env = dict(os.environ)
        env["ION_OF_NOTES_OWNER_PASSWORD"] = self.password
        self.process = subprocess.Popen(
            [
                str(self.binary),
                "--serve",
                f"127.0.0.1:{self.port}",
                "--database",
                str(self.database),
            ],
            stdout=log,
            stderr=subprocess.STDOUT,
            env=env,
        )
        deadline = time.time() + 15
        while time.time() < deadline:
            try:
                status, _ = self.request("GET", "/health")
                if status == 200:
                    return
            except Exception:
                time.sleep(0.2)
        raise Failure("disposable server did not become healthy")

    def stop(self):
        if self.process is not None and self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()
        self.process = None

    def request(self, method: str, path: str, body=None, token: str | None = None):
        url = f"http://127.0.0.1:{self.port}{path}"
        payload = None
        headers = {}
        if body is not None:
            payload = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        if token:
            headers["Authorization"] = f"Bearer {token}"
        if path.startswith("/api/v2/"):
            headers["Ion-Of-Notes-Version"] = "2026-11-08"
        req = urllib.request.Request(url, data=payload, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=10) as response:
                raw = response.read()
                return response.status, json.loads(raw) if raw else None
        except urllib.error.HTTPError as error:
            return error.code, error.read().decode(errors="replace")

    def login(self) -> str:
        status, data = self.request(
            "POST",
            "/api/v2/auth/login",
            {"email": "owner@workspace.local", "password": self.password},
        )
        if status != 200:
            raise Failure(f"server login failed: {status} {data}")
        return data["data"]["token"]

    def page(self, token: str, page_id: str = "p-home") -> dict:
        status, data = self.request("GET", f"/api/v2/pages/{page_id}", token=token)
        if status != 200:
            raise Failure(f"page read failed: {status} {data}")
        return data["data"]

    def patch_block(self, token: str, page_id: str, block_id: str, append: str):
        page = self.page(token, page_id)
        blocks = page["blocks"]

        def visit(items):
            for block in items:
                if block["id"] == block_id:
                    block["text"] = block["text"] + append
                    return True
                if visit(block.get("children", [])):
                    return True
            return False

        if not visit(blocks):
            raise Failure(f"block {block_id} not found")
        status, data = self.request("PATCH", f"/api/v2/pages/{page_id}", page, token=token)
        if status != 200:
            raise Failure(f"remote page edit failed: {status} {data}")
        return data["data"]


def wait_until(description: str, predicate, timeout: float = 20.0, interval: float = 0.5):
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        last = predicate()
        if last:
            return last
        time.sleep(interval)
    raise Failure(f"timed out waiting for {description}: {last!r}")


def find_token(
    tokens: list[dict],
    text: str,
    *,
    min_x: int | None = None,
    max_x: int | None = None,
    min_y: int | None = None,
    exact: bool = False,
) -> dict | None:
    lowered = text.lower()
    for token in tokens:
        candidate = token["text"].lower()
        matched = token["text"] == text if exact else lowered in candidate
        if not matched:
            continue
        if min_x is not None and token["x"] < min_x:
            continue
        if max_x is not None and token["x"] > max_x:
            continue
        if min_y is not None and token["y"] < min_y:
            continue
        return token
    return None


def tap_token(adb: Adb, token: dict):
    adb.tap(token["x"] + token["w"] // 2, token["y"] + token["h"] // 2)


def focus_home_paragraph(adb: Adb, output: Path, label: str) -> None:
    # A resumed app may still show the soft keyboard from the previous edit;
    # hide it first so the page content is back in the OCR viewport.
    adb.hide_ime()
    time.sleep(0.4)
    shot = adb.screenshot(output / f"{label}-locate.png")
    tokens = ocr_tokens(shot)
    # The Home page's first text block contains the word "grouped". The sidebar
    # never contains it, so x > 400 selects the page content block.
    token = find_token(tokens, "grouped", min_x=400, min_y=300)
    if token is None:
        raise Failure("could not locate Home paragraph via OCR")
    adb.tap(token["x"] + token["w"] // 2, token["y"] + token["h"] // 2 + 4)
    time.sleep(0.8)
    if not adb.wait_ime(True, 2.0):
        # A second tap at the paragraph start reliably focuses it on some IME
        # states; fail honestly if the keyboard still does not appear.
        token = find_token(
            ocr_tokens(adb.screenshot(output / f"{label}-locate-2.png")),
            "grouped",
            min_x=400,
            min_y=300,
        )
        if token is None:
            raise Failure("could not re-locate Home paragraph via OCR")
        adb.tap(token["x"], token["y"] + token["h"] // 2 + 4)
        time.sleep(0.8)
    if not adb.wait_ime(True, 2.0):
        raise Failure("tapping Home paragraph did not focus the editor/IME")


def screen_contains(adb: Adb, output: Path, label: str, marker: str) -> bool:
    xml = adb.ui_xml()
    if marker in xml:
        return True
    shot = adb.screenshot(output / f"{label}-screen.png")
    tokens = ocr_tokens(shot)
    joined = "".join(token["text"] for token in tokens)
    return marker.lower() in joined.lower()


def ensure_connected(adb: Adb, output: Path, password: str, port: int):
    adb.force_stop()
    adb.launch()
    shot = adb.screenshot(output / "after-launch.png")
    tokens = ocr_tokens(shot)
    if find_token(tokens, "self-hosted") is not None and find_token(tokens, "Welcome") is not None:
        # First-run modal: choose the primary Local workspace button. This
        # creates the local profile used before switching to the self-hosted
        # server in Settings.
        x0, y0, x1, y1 = blue_button_box(shot, 300, 1000)
        adb.tap((x0 + x1) // 2, (y0 + y1) // 2)
        time.sleep(2.5)
        shot = adb.screenshot(output / "after-local-choice.png")
        tokens = ocr_tokens(shot)
    # Open Settings from the sidebar.
    settings = find_token(tokens, "Settings", max_x=400, exact=True)
    if settings is None:
        # Sidebar could be closed; toggle/open via OCR after screenshot.
        raise Failure("could not locate sidebar Settings entry")
    tap_token(adb, settings)
    time.sleep(1.0)
    shot = adb.screenshot(output / "settings-open.png")
    tokens = ocr_tokens(shot)
    server_nav = find_token(tokens, "Server", max_x=400, exact=True)
    if server_nav is None:
        # Prefer the nav row above the page content.
        server_nav = find_token(tokens, "Server", min_x=80, max_x=400)
    if server_nav is None:
        raise Failure("could not locate Settings Server page")
    tap_token(adb, server_nav)
    time.sleep(1.0)
    shot = adb.screenshot(output / "settings-server.png")
    tokens = ocr_tokens(shot)
    password_label = find_token(tokens, "Password", min_x=500, exact=True)
    if password_label is None:
        raise Failure("could not locate Password field on Settings Server page")
    # The input sits directly under its caption. The caption's center +32 px is
    # inside the rendered text box on the 1920x1200 tablet layout.
    field_x = password_label["x"] + password_label["w"] + 180
    field_y = password_label["y"] + password_label["h"] // 2 + 38
    adb.tap(field_x, field_y)
    if not adb.wait_ime(True, 3.0):
        raise Failure("tapping server Password field did not open the soft keyboard")
    adb.text(password)
    adb.hide_ime()
    shot = adb.screenshot(output / "settings-server-filled.png")
    x0, y0, x1, y1 = blue_button_box(shot, 450, 1050)
    adb.tap((x0 + x1) // 2, (y0 + y1) // 2)
    time.sleep(3.0)
    shot = adb.screenshot(output / "settings-server-connected.png")
    tokens = ocr_tokens(shot)
    if find_token(tokens, "Connected") is None and find_token(tokens, "Active node") is None:
        text = run(["tesseract", str(shot), "stdout"]).stdout
        raise Failure(f"server connection did not confirm success:\n{text[-1200:]}")
    # Cold relaunch closes Settings and validates remembered-session restore.
    adb.force_stop()
    adb.launch(4.0)
    shot = adb.screenshot(output / "server-session-restored.png")
    tokens = ocr_tokens(shot)
    if find_token(tokens, "Self-hosted server") is not None:
        raise Failure("Settings dialog remained open after cold relaunch")
    wait_until(
        "workspace Home paragraph after session restore",
        lambda: find_token(
            ocr_tokens(adb.screenshot(output / "restore-wait.png")),
            "grouped",
            min_x=400,
            min_y=300,
        ),
        timeout=15.0,
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", default="")
    parser.add_argument(
        "--apk", default="dist/android-arm64-v8a/ion-of-notes.apk"
    )
    parser.add_argument("--output", default="target/android/physical/r33-edit-protocol")
    parser.add_argument("--server-binary", default="target/debug/ion-of-notes-server")
    parser.add_argument("--owner-password", default="OwnerPass123")
    parser.add_argument("--port", type=int, default=8787)
    parser.add_argument("--skip-install", action="store_true")
    parser.add_argument("--keep-data", action="store_true")
    args = parser.parse_args()

    sdk = Path(
        os.environ.get("ANDROID_SDK_ROOT")
        or os.environ.get("ANDROID_HOME")
        or Path.home() / "Android" / "Sdk"
    )
    adb_path = os.environ.get("ADB") or (
        str(sdk / "platform-tools" / "adb")
        if (sdk / "platform-tools" / "adb").exists()
        else shutil.which("adb")
    )
    if not adb_path or not Path(adb_path).exists():
        print("adb not found", file=sys.stderr)
        return 2
    if shutil.which("tesseract") is None:
        print("tesseract OCR is required for the physical edit protocol", file=sys.stderr)
        return 2
    apk = Path(args.apk)
    if not apk.is_absolute():
        apk = ROOT / apk
    if not apk.is_file():
        print(f"APK not found: {apk}", file=sys.stderr)
        return 2
    server_binary = Path(args.server_binary)
    if not server_binary.is_absolute():
        server_binary = ROOT / server_binary
    if not server_binary.is_file():
        print(f"server binary not found: {server_binary}", file=sys.stderr)
        return 2
    output = Path(args.output)
    if not output.is_absolute():
        output = ROOT / output
    output.mkdir(parents=True, exist_ok=True)

    adb = Adb(adb_path, args.serial)
    if not args.serial:
        lines = run([adb_path, "devices"]).stdout.splitlines()[1:]
        for line in lines:
            parts = line.split()
            if len(parts) >= 2 and parts[1] == "device":
                adb.serial = parts[0]
                break
    if not adb.serial:
        print("no connected ADB device in 'device' state", file=sys.stderr)
        return 2
    # Reject an occupied loopback port early: the current UI default URL uses
    # 127.0.0.1:8787, and reusing a foreign server would invalidate evidence.
    internal_port = args.port + 1
    for port in (args.port, internal_port):
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.3):
                print(f"port {port} is already in use", file=sys.stderr)
                return 2
        except OSError:
            pass

    server = Server(server_binary, output, args.owner_password, internal_port)
    proxy = TcpProxy(args.port, internal_port)
    checks: dict[str, bool] = {}
    device_model = adb.shell("getprop", "ro.product.model").stdout.strip()
    device_api = adb.shell("getprop", "ro.build.version.sdk").stdout.strip()
    apk_sha = hashlib.sha256(apk.read_bytes()).hexdigest()
    summary: dict = {
        "spec": 854,
        "status": "failed",
        "device_model": device_model,
        "android_api": int(device_api) if device_api.isdigit() else device_api,
        "apk_sha256": apk_sha,
        "source_commit": run(["git", "rev-parse", "HEAD"], capture=True).stdout.strip(),
        "source_dirty": bool(run(["git", "status", "--porcelain"], capture=True).stdout.strip()),
        "checks": checks,
        "evidence": {},
        "recorded_at": None,
    }
    reverse_added = False
    try:
        if not args.skip_install:
            adb.shell("input", "keyevent", "KEYCODE_WAKEUP")
            adb.shell("wm", "dismiss-keyguard")
            if not args.keep_data:
                adb.cmd("uninstall", "com.ionofnotes.app")
            install = adb.cmd("install", "-r", str(apk))
            (output / "install.txt").write_text(install.stdout + install.stderr)
            if install.returncode != 0 or "Success" not in install.stdout:
                raise Failure("APK install failed")
            checks["clean_install"] = True
            adb.shell("logcat", "-c")
        else:
            checks["clean_install"] = False
        server.start()
        proxy.start()
        adb.reverse_add(args.port)
        reverse_added = True
        token = server.login()

        ensure_connected(adb, output, args.owner_password, args.port)
        checks["server_session_restored"] = True
        adb.screenshot(output / "connected-home.png")

        # 1) Pending edit + immediate force-stop.
        pending = "R33Pend1"
        if pending in json.dumps(server.page(token)):
            raise Failure("disposable workspace unexpectedly contains pending marker")
        focus_home_paragraph(adb, output, "pending")
        adb.text(pending)
        adb.screenshot(output / "pending-after-input.png")
        time.sleep(0.3)
        adb.force_stop()
        adb.launch(4.0)
        wait_until(
            "pending edit persisted on server",
            lambda: pending in json.dumps(server.page(token)),
            timeout=15.0,
        )
        checks["pending_edit_persisted"] = True
        wait_until(
            "pending edit visible after relaunch",
            lambda: screen_contains(adb, output, "pending", pending),
            timeout=15.0,
        )
        checks["pending_edit_visible_after_relaunch"] = True
        adb.screenshot(output / "pending-after-relaunch.png")

        # 2) Background/resume pending edit retention.
        background = "R33Bg1"
        focus_home_paragraph(adb, output, "background")
        adb.text(background)
        adb.keyevent("KEYCODE_HOME")
        time.sleep(1.5)
        adb.launch(3.5)
        wait_until(
            "background edit persisted on server",
            lambda: background in json.dumps(server.page(token)),
            timeout=15.0,
        )
        checks["background_edit_persisted"] = True
        wait_until(
            "background edit visible after resume",
            lambda: screen_contains(adb, output, "background", background),
            timeout=15.0,
        )
        checks["background_edit_visible_after_resume"] = True
        adb.screenshot(output / "background-after-resume.png")

        # 3) Offline edit retry + non-overlapping remote conflict merge.
        # Stopping the loopback proxy closes the tablet's live sockets while
        # keeping the disposable server reachable for the host-side edit.
        proxy.stop()
        time.sleep(0.5)
        offline = "R33Off1"
        focus_home_paragraph(adb, output, "offline")
        adb.text(offline)
        adb.screenshot(output / "offline-after-input.png")
        time.sleep(1.2)
        offline_shot = adb.screenshot(output / "offline-retry.png")
        offline_text = run(["tesseract", str(offline_shot), "stdout"]).stdout
        (output / "offline-retry.txt").write_text(offline_text)
        if offline in json.dumps(server.page(token)):
            raise Failure("offline edit reached the server before reconnect")
        checks["offline_edit_queued_locally"] = True
        remote_marker = "R33Remote1"
        server.patch_block(token, "p-home", "h4", remote_marker)
        checks["remote_concurrent_edit_saved"] = True
        proxy.start()
        wait_until(
            "offline and remote edits merged on server",
            lambda: (lambda text: offline in text and remote_marker in text)(
                json.dumps(server.page(token))
            ),
            timeout=25.0,
        )
        checks["offline_conflict_merged_on_server"] = True
        wait_until(
            "offline and remote edits merged in tablet UI",
            lambda: screen_contains(adb, output, "merged-offline", offline)
            and screen_contains(adb, output, "merged-remote", remote_marker),
            timeout=25.0,
        )
        checks["offline_conflict_merged_in_ui"] = True
        adb.screenshot(output / "after-conflict-merge.png")
        # Final cold relaunch keeps the merged result visible.
        adb.force_stop()
        adb.launch(4.0)
        wait_until(
            "merged markers visible after final relaunch",
            lambda: screen_contains(adb, output, "final-offline", offline)
            and screen_contains(adb, output, "final-remote", remote_marker),
            timeout=20.0,
        )
        checks["merged_result_survives_relaunch"] = True
        adb.screenshot(output / "final-relaunch.png")

        required = [
            "server_session_restored",
            "pending_edit_persisted",
            "pending_edit_visible_after_relaunch",
            "background_edit_persisted",
            "background_edit_visible_after_resume",
            "offline_edit_queued_locally",
            "remote_concurrent_edit_saved",
            "offline_conflict_merged_on_server",
            "offline_conflict_merged_in_ui",
            "merged_result_survives_relaunch",
        ]
        missing = [name for name in required if not checks.get(name)]
        if missing:
            raise Failure(f"failed protocol checks: {', '.join(missing)}")
        checks["logcat_clean"] = not any(
            token in adb.shell("logcat", "-d", "-v", "threadtime").stdout
            for token in (
                "ion-of-notes Android startup failed",
                "Process: com.ionofnotes.app",
                "panicked at",
            )
        )
        if not checks["logcat_clean"]:
            raise Failure("runtime panic/startup error found in logcat")
        summary["status"] = "passed"
        summary["evidence"] = {
            "connected_home": str(output / "connected-home.png"),
            "pending_after_relaunch": str(output / "pending-after-relaunch.png"),
            "background_after_resume": str(output / "background-after-resume.png"),
            "offline_retry": str(output / "offline-retry.png"),
            "after_conflict_merge": str(output / "after-conflict-merge.png"),
            "final_relaunch": str(output / "final-relaunch.png"),
            "server_log": str(output / "server.log"),
        }
        summary["recorded_at"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
        (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
        print(f"Android physical edit/recovery/conflict protocol passed: {output}")
        return 0
    except Exception as error:  # noqa: BLE001
        (output / "error.txt").write_text(str(error) + "\n")
        summary["error"] = str(error)
        summary["checks"] = checks
        summary["recorded_at"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
        (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
        print(f"Android physical edit protocol failed: {error}", file=sys.stderr)
        return 1
    finally:
        proxy.stop()
        if reverse_added:
            adb.reverse_remove(args.port)
        server.stop()


if __name__ == "__main__":
    raise SystemExit(main())
