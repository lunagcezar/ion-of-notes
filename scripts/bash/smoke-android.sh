#!/usr/bin/env bash
# Launch the Android tablet APK in a headless emulator (or attached device with
# --serial) and capture smoke evidence (spec-396, parity with PowerShell).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
avd="ion-of-notes-smoke"
apk="target/android/ion-of-notes.apk"
timeout=120
settle=12
port=5556
skip_build=0
serial_override=""
while [ $# -gt 0 ]; do
    case "$1" in
        --avd|-Avd) avd="$2"; shift 2 ;;
        --apk|-Apk) apk="$2"; shift 2 ;;
        --timeout|-TimeoutSeconds) timeout="$2"; shift 2 ;;
        --settle|-SettleSeconds) settle="$2"; shift 2 ;;
        --port|-Port) port="$2"; shift 2 ;;
        --serial|-Serial) serial_override="$2"; shift 2 ;;
        --skip-build|-SkipBuild) skip_build=1; shift ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
[ -d "$sdk" ] || { echo "Android SDK not found at $sdk" >&2; exit 1; }
adb="$sdk/platform-tools/adb"
[ -x "$adb" ] || adb="$(command -v adb || true)"
[ -n "$adb" ] && [ -x "$adb" ] || { echo "adb not found under $sdk/platform-tools" >&2; exit 1; }
emulator="$sdk/emulator/emulator"
out="$apk"
case "$out" in /*) ;; *) out="$root/$out" ;; esac
if [ ! -f "$out" ]; then
    if [ "$skip_build" -eq 1 ]; then echo "APK not found at $out and --skip-build was set" >&2; exit 1; fi
    abi_for_emulator="x86_64"
    if [ -n "$serial_override" ]; then
        cpu="$("$adb" -s "$serial_override" shell getprop ro.product.cpu.abi 2>/dev/null | tr -d '\r' || true)"
        case "$cpu" in arm64*) abi_for_emulator="arm64-v8a" ;; esac
    fi
    bash "$(dirname "$0")/build-android.sh" --abi "$abi_for_emulator" --output "$out"
fi
serial="${serial_override:-emulator-$port}"
evidence="$root/target/android/smoke"
mkdir -p "$evidence"
emulator_log="$evidence/emulator.log"
emulator_err="$evidence/emulator.err.log"
logcat="$evidence/logcat.txt"
screenshot="$evidence/first-frame.png"
summary="$evidence/summary.json"
launch_log="$evidence/launch.txt"
emulator_pid=""
status="starting"
error=""
cleanup() {
    local code=$?
    if [ "$code" -ne 0 ]; then status="failed"; fi
    if [ "$status" != "runtime-smoke-captured" ]; then
        python3 - "$summary" "$status" "$error" "$avd" "$serial" "$out" \
            "$evidence" "$launch_log" "$logcat" "$emulator_log" <<'PY' || true
import datetime, hashlib, json, sys
from pathlib import Path
summary, status, error, avd, serial, apk, evidence, launch, logcat, emulator_log = sys.argv[1:]
data = {
    "spec": 396,
    "avd": avd,
    "serial": serial,
    "apk": apk,
    "apk_sha256": hashlib.sha256(Path(apk).read_bytes()).hexdigest() if Path(apk).exists() else "",
    "started_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "finished_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "screenshot": str(Path(evidence) / "first-frame.png"),
    "logcat": logcat,
    "emulator_log": emulator_log,
    "status": "failed",
}
if error:
    data["error"] = error
Path(summary).write_text(json.dumps(data, indent=2))
PY
    fi
    if [ -n "$emulator_pid" ] && kill -0 "$emulator_pid" 2>/dev/null; then
        "$adb" -s "$serial" emu kill >/dev/null 2>&1 || true
        sleep 1
        kill "$emulator_pid" >/dev/null 2>&1 || true
    fi
    exit "$code"
}
trap cleanup EXIT
if [ -z "$serial_override" ]; then
    [ -x "$emulator" ] || { echo "Android emulator not found at $emulator" >&2; exit 1; }
    avds="$("$emulator" -list-avds 2>/dev/null || true)"
    if ! printf '%s\n' "$avds" | grep -qx "$avd"; then
        avd_manager="$(find "$sdk/cmdline-tools" -type f \( -name avdmanager -o -name avdmanager.bat \) 2>/dev/null | head -n 1 || true)"
        if [ -z "$avd_manager" ]; then
            echo "No Android system image is installed. Install one with sdkmanager (for example 'system-images;android-35;google_apis;x86_64') before running emulator smoke. Create an AVD named '$avd' afterward." >&2
            exit 1
        fi
        image_dir="$(find "$sdk/system-images" -mindepth 3 -maxdepth 3 -type d \( -name x86_64 -o -name arm64-v8a \) 2>/dev/null | sort | tail -n 1 || true)"
        [ -n "$image_dir" ] || { echo "No Android system image is installed. Install one with sdkmanager (for example 'system-images;android-35;google_apis;x86_64') before running emulator smoke. Create an AVD named '$avd' afterward." >&2; exit 1; }
        rel="${image_dir#"$sdk/system-images/"}"
        image_id="system-images;${rel//\//;}"
        echo "Creating AVD $avd from $image_id"
        echo no | "$avd_manager" create avd -n "$avd" -k "$image_id" --force
    fi
    echo "Starting emulator $avd on $serial"
    "$emulator" -avd "$avd" -port "$port" -no-window -no-audio -no-boot-anim \
        -no-snapshot -wipe-data -gpu swiftshader_indirect \
        >"$emulator_log" 2>"$emulator_err" &
    emulator_pid=$!
    end=$(( $(date +%s) + timeout ))
    while true; do
        if ! kill -0 "$emulator_pid" 2>/dev/null; then
            error="emulator exited before boot: $(tail -n 20 "$emulator_err" 2>/dev/null || true)"
            echo "$error" >&2; exit 1
        fi
        if "$adb" devices 2>/dev/null | grep -q "$serial"; then break; fi
        if [ "$(date +%s)" -gt "$end" ]; then error="emulator $serial did not appear within $timeout seconds"; echo "$error" >&2; exit 1; fi
        sleep 0.5
    done
    "$adb" -s "$serial" wait-for-device
    while true; do
        boot="$("$adb" -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)"
        pm_ready="$("$adb" -s "$serial" shell pm path android 2>/dev/null | tr -d '\r' || true)"
        if [ "$boot" = 1 ] && printf '%s' "$pm_ready" | grep -q 'package:'; then break; fi
        if ! kill -0 "$emulator_pid" 2>/dev/null; then error="emulator exited during boot"; echo "$error" >&2; exit 1; fi
        if [ "$(date +%s)" -gt "$end" ]; then error="emulator $serial did not finish booting within $timeout seconds"; echo "$error" >&2; exit 1; fi
        sleep 1
    done
else
    "$adb" -s "$serial" wait-for-device
fi
install_out="$("$adb" -s "$serial" install -r "$out" 2>&1 || true)"
if ! printf '%s' "$install_out" | grep -q 'Success'; then error="APK install failed: $install_out"; echo "$error" >&2; exit 1; fi
launch="$("$adb" -s "$serial" shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity 2>&1 || true)"
printf '%s\n' "$launch" >"$launch_log"
if ! printf '%s' "$launch" | grep -q 'Status: ok'; then error="Activity launch failed: $launch"; echo "$error" >&2; exit 1; fi
sleep "$settle"
pid_text=""
for _ in 1 2 3 4 5; do
    pid_text="$("$adb" -s "$serial" shell pidof com.ionofnotes.app 2>/dev/null | tr -d '\r' || true)"
    [ -n "$pid_text" ] && break
    sleep 2
done
if [ -z "$pid_text" ]; then
    "$adb" -s "$serial" logcat -d -v threadtime >"$logcat" 2>&1 || true
    error="The Android process was not alive after launch; inspect logcat.txt"
    echo "$error" >&2; exit 1
fi
log_text=""
for _ in 1 2 3 4 5; do
    candidate="$("$adb" -s "$serial" logcat -d -v threadtime 2>&1 || true)"
    if printf '%s' "$candidate" | grep -Eq 'ionofnotes\.app|ion-of-notes Android|Displayed com\.ionofnotes'; then
        log_text="$candidate"; break
    fi
    "$adb" -s "$serial" wait-for-device || true
    sleep 2
done
if [ -z "$log_text" ]; then
    error="Could not collect Android logcat evidence for ion-of-notes"
    echo "$error" >&2; exit 1
fi
printf '%s\n' "$log_text" >"$logcat"
if printf '%s' "$log_text" | grep -Eq 'ion-of-notes Android startup failed|Process: com\.ionofnotes\.app|panicked at'; then
    error="Android runtime errors were found for ion-of-notes; inspect logcat.txt"
    echo "$error" >&2; exit 1
fi
captured=0
for _ in 1 2 3 4 5; do
    "$adb" -s "$serial" wait-for-device || true
    if "$adb" -s "$serial" exec-out screencap -p >"$screenshot" 2>/dev/null && [ "$(stat -c %s "$screenshot" 2>/dev/null || echo 0)" -ge 1024 ]; then
        captured=1; break
    fi
    sleep 2
done
if [ "$captured" -ne 1 ]; then
    error="Emulator screenshot capture failed or produced an empty image"
    echo "$error" >&2; exit 1
fi
status="runtime-smoke-captured"
python3 - "$summary" "$status" "$avd" "$serial" "$out" "$evidence" "$pid_text" <<'PY'
import datetime, hashlib, json, sys
from pathlib import Path
summary, status, avd, serial, apk, evidence, pid_text = sys.argv[1:]
data = {
    "spec": 396,
    "avd": avd,
    "serial": serial,
    "apk": apk,
    "apk_sha256": hashlib.sha256(Path(apk).read_bytes()).hexdigest(),
    "started_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "finished_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "screenshot": str(Path(evidence) / "first-frame.png"),
    "logcat": str(Path(evidence) / "logcat.txt"),
    "emulator_log": str(Path(evidence) / "emulator.log"),
    "pid": pid_text,
    "status": status,
}
Path(summary).write_text(json.dumps(data, indent=2))
PY
echo "Android smoke evidence: $evidence"
