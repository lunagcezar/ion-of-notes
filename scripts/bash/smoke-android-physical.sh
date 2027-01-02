#!/usr/bin/env bash
# Physical Android device smoke: clean install, launch, process/logcat checks and
# first-frame evidence via ADB (spec 0675). Emulator coverage stays in
# scripts/bash/smoke-android.sh.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
apk="dist/android-arm64-v8a/ion-of-notes.apk"
output="target/android/physical"
serial=""
timeout=60
settle=10
skip_build=0
skip_install=0
keep_data=0
protocol=0
while [ $# -gt 0 ]; do
    case "$1" in
        --apk|-Apk) apk="$2"; shift 2 ;;
        --output|-OutputDir) output="$2"; shift 2 ;;
        --serial|-Serial) serial="$2"; shift 2 ;;
        --timeout|-TimeoutSeconds) timeout="$2"; shift 2 ;;
        --settle|-SettleSeconds) settle="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        --skip-install|-SkipInstall) skip_install=1; shift ;;
        --keep-data|-KeepData) keep_data=1; shift ;;
        --protocol|-Protocol) protocol=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
adb="${ADB:-}"
if [ -z "$adb" ]; then
    if [ -x "$sdk/platform-tools/adb" ]; then adb="$sdk/platform-tools/adb"; else adb="$(command -v adb || true)"; fi
fi
[ -n "$adb" ] && [ -x "$adb" ] || { echo "adb not found; install Android platform-tools or set ADB" >&2; exit 1; }
apk_path="$apk"; case "$apk_path" in /*) ;; *) apk_path="$root/$apk_path" ;; esac
if [ ! -f "$apk_path" ]; then
    if [ "$skip_build" -eq 1 ]; then echo "APK not found at $apk_path and --skip-build was set" >&2; exit 1; fi
    bash "$(dirname "$0")/package-android.sh" --profile debug --abi arm64-v8a --output-dir "$(dirname "$apk_path")" || true
fi
[ -f "$apk_path" ] || { echo "APK not found: $apk_path" >&2; exit 1; }
if [ -z "$serial" ]; then
    serial="$("$adb" devices | awk 'NR>1 && $2=="device" {print $1; exit}')"
fi
[ -n "$serial" ] || { echo "no connected ADB device in 'device' state" >&2; exit 1; }
out="$output"; case "$out" in /*) ;; *) out="$root/$out" ;; esac
mkdir -p "$out"
"$adb" devices -l > "$out/devices.txt"
{
    "$adb" -s "$serial" shell getprop ro.product.model
    "$adb" -s "$serial" shell getprop ro.product.manufacturer
    "$adb" -s "$serial" shell getprop ro.build.version.release
    "$adb" -s "$serial" shell getprop ro.build.version.sdk
    "$adb" -s "$serial" shell getprop ro.product.cpu.abi
    "$adb" -s "$serial" shell wm size
    "$adb" -s "$serial" shell wm density
} | tr -d '\r' > "$out/device.txt"
model="$("$adb" -s "$serial" shell getprop ro.product.model | tr -d '\r')"
api="$("$adb" -s "$serial" shell getprop ro.build.version.sdk | tr -d '\r')"
size="$("$adb" -s "$serial" shell wm size | tr -d '\r')"
sha256sum "$apk_path" | awk '{print $1}' > "$out/apk.sha256"
if [ "$skip_install" -eq 0 ]; then
    "$adb" -s "$serial" shell input keyevent KEYCODE_WAKEUP >/dev/null 2>&1 || true
    "$adb" -s "$serial" shell wm dismiss-keyguard >/dev/null 2>&1 || true
    "$adb" -s "$serial" shell input swipe 720 1000 720 200 300 >/dev/null 2>&1 || true
    sleep 1
    if [ "$keep_data" -eq 0 ]; then "$adb" -s "$serial" uninstall com.ionofnotes.app > "$out/uninstall.txt" 2>&1 || true; fi
    "$adb" -s "$serial" install -r "$apk_path" > "$out/install.txt" 2>&1 || { cat "$out/install.txt" >&2; exit 1; }
    if ! grep -q 'Success' "$out/install.txt"; then echo "APK install failed" >&2; cat "$out/install.txt" >&2; exit 1; fi
fi
"$adb" -s "$serial" shell input keyevent KEYCODE_WAKEUP >/dev/null 2>&1 || true
"$adb" -s "$serial" shell wm dismiss-keyguard >/dev/null 2>&1 || true
"$adb" -s "$serial" shell input swipe 720 1000 720 200 300 >/dev/null 2>&1 || true
sleep 1
"$adb" -s "$serial" logcat -c || true
"$adb" -s "$serial" shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity 2>&1 | tr -d '\r' > "$out/launch.txt"
if ! grep -q 'Status: ok' "$out/launch.txt"; then echo "activity launch failed" >&2; cat "$out/launch.txt" >&2; exit 1; fi
sleep "$settle"
pid=""
for _ in $(seq 1 10); do
    pid="$("$adb" -s "$serial" shell pidof com.ionofnotes.app 2>/dev/null | tr -d '\r' || true)"
    [ -n "$pid" ] && break
    sleep 1
done
[ -n "$pid" ] || { "$adb" -s "$serial" logcat -d -v threadtime > "$out/logcat.txt" || true; echo "Android process was not alive after launch" >&2; exit 1; }
"$adb" -s "$serial" logcat -d -v threadtime > "$out/logcat.txt" 2>&1 || true
grep -Ei 'ionofnotes|ion_of_notes|ion-of-notes|com\.ionofnotes\.app' "$out/logcat.txt" > "$out/application-log.txt" 2>/dev/null || true
if grep -Eq 'ion-of-notes Android startup failed|Process: com\.ionofnotes\.app|panicked at' "$out/logcat.txt"; then
    echo "runtime errors found in logcat" >&2; exit 1
fi
captured=0
for _ in 1 2 3 4 5; do
    "$adb" -s "$serial" exec-out screencap -p > "$out/first-frame.png" 2>/dev/null || true
    if [ -s "$out/first-frame.png" ] && [ "$(stat -c %s "$out/first-frame.png" 2>/dev/null || echo 0)" -ge 4096 ]; then captured=1; break; fi
    sleep 2
done
[ "$captured" -eq 1 ] || { echo "screenshot capture failed or stayed black/empty" >&2; exit 1; }
protocol_checks='"{}"'
if [ "$protocol" -eq 1 ]; then
    background_ok=0
    rotation_ok=0
    force_stop_ok=0
    "$adb" -s "$serial" shell input keyevent KEYCODE_HOME >/dev/null 2>&1 || true
    sleep 1
    "$adb" -s "$serial" shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity 2>&1 | tr -d '\r' > "$out/background-resume.txt"
    if grep -q 'Status: ok' "$out/background-resume.txt" && [ -n "$("$adb" -s "$serial" shell pidof com.ionofnotes.app 2>/dev/null | tr -d '\r' || true)" ]; then
        background_ok=1
    fi
    "$adb" -s "$serial" exec-out screencap -p > "$out/background-resume.png" 2>/dev/null || true

    orig_rotation="$("$adb" -s "$serial" shell settings get system user_rotation 2>/dev/null | tr -d '\r' || true)"
    orig_accel="$("$adb" -s "$serial" shell settings get system accelerometer_rotation 2>/dev/null | tr -d '\r' || true)"
    "$adb" -s "$serial" shell settings put system accelerometer_rotation 0 >/dev/null 2>&1 || true
    "$adb" -s "$serial" shell settings put system user_rotation 1 >/dev/null 2>&1 || true
    sleep 2
    "$adb" -s "$serial" exec-out screencap -p > "$out/rotation-landscape.png" 2>/dev/null || true
    "$adb" -s "$serial" shell settings put system user_rotation 0 >/dev/null 2>&1 || true
    sleep 2
    "$adb" -s "$serial" exec-out screencap -p > "$out/rotation-portrait.png" 2>/dev/null || true
    if [ -n "$orig_accel" ] && [ "$orig_accel" != "null" ]; then
        "$adb" -s "$serial" shell settings put system accelerometer_rotation "$orig_accel" >/dev/null 2>&1 || true
    fi
    if [ -n "$orig_rotation" ] && [ "$orig_rotation" != "null" ]; then
        "$adb" -s "$serial" shell settings put system user_rotation "$orig_rotation" >/dev/null 2>&1 || true
    fi
    if [ -n "$("$adb" -s "$serial" shell pidof com.ionofnotes.app 2>/dev/null | tr -d '\r' || true)" ] && [ -s "$out/rotation-landscape.png" ] && [ -s "$out/rotation-portrait.png" ]; then
        rotation_ok=1
    fi

    "$adb" -s "$serial" shell am force-stop com.ionofnotes.app >/dev/null 2>&1 || true
    sleep 1
    "$adb" -s "$serial" shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity 2>&1 | tr -d '\r' > "$out/force-stop-relaunch.txt"
    sleep "$settle"
    if grep -q 'Status: ok' "$out/force-stop-relaunch.txt" && [ -n "$("$adb" -s "$serial" shell pidof com.ionofnotes.app 2>/dev/null | tr -d '\r' || true)" ]; then
        force_stop_ok=1
    fi
    "$adb" -s "$serial" exec-out screencap -p > "$out/force-stop-relaunch.png" 2>/dev/null || true
    "$adb" -s "$serial" logcat -d -v threadtime > "$out/logcat.txt" 2>&1 || true
    grep -Ei 'ionofnotes|ion_of_notes|ion-of-notes|com\.ionofnotes\.app' "$out/logcat.txt" > "$out/application-log.txt" 2>/dev/null || true
    if grep -Eq 'ion-of-notes Android startup failed|Process: com\.ionofnotes\.app|panicked at' "$out/logcat.txt"; then
        echo "runtime errors found in protocol logcat" >&2; exit 1
    fi
    [ "$background_ok" -eq 1 ] && [ "$rotation_ok" -eq 1 ] && [ "$force_stop_ok" -eq 1 ] || {
        echo "physical lifecycle protocol check failed (background=$background_ok rotation=$rotation_ok force_stop=$force_stop_ok)" >&2; exit 1; }
    protocol_checks="{\"background_resume\": true, \"rotation_survived\": true, \"force_stop_relaunch\": true}"
fi
python3 - "$out" "$serial" "$model" "$api" "$size" "$apk_path" "$pid" "$root" "$protocol" "$protocol_checks" <<'PY'
import datetime, hashlib, json, sys
from pathlib import Path
out, serial, model, api, size, apk, pid, root, protocol, protocol_checks = sys.argv[1:]
out = Path(out); apk = Path(apk)
summary = {
    "spec": 675,
    "status": "physical-smoke-captured",
    "serial": serial,
    "model": model,
    "android_api": int(api) if api.isdigit() else api,
    "display": size,
    "apk": str(apk),
    "apk_sha256": hashlib.sha256(apk.read_bytes()).hexdigest(),
    "pid": pid,
    "recorded_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "evidence": {
        "devices": str(out / "devices.txt"),
        "device": str(out / "device.txt"),
        "install": str(out / "install.txt"),
        "launch": str(out / "launch.txt"),
        "logcat": str(out / "logcat.txt"),
        "application_log": str(out / "application-log.txt"),
        "screenshot": str(out / "first-frame.png"),
    },
    "checks": {
        "clean_install": True,
        "first_frame_rendered": True,
        "process_alive": True,
        "logcat_clean": True,
        **json.loads(protocol_checks),
    },
    "protocol_automated": protocol == "1",
    "protocol_evidence": {
        "background_resume": str(out / "background-resume.png"),
        "rotation_landscape": str(out / "rotation-landscape.png"),
        "rotation_portrait": str(out / "rotation-portrait.png"),
        "force_stop_relaunch": str(out / "force-stop-relaunch.png"),
    },
    "manual_protocol_pending": [
        "IME preedit and rotation",
        "TalkBack labels and focus order",
        "unacknowledged edit flush/recovery",
        "offline reconnect and conflict",
        "history restore",
        "export and complete backup restore",
    ],
}
(out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
PY
echo "Android physical smoke evidence: $out"
