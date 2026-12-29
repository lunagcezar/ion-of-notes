# Android physical tablet validation protocol (specs 0586 and 0675)

Status: **Automated physical smoke verified** on a connected Samsung Galaxy
Tab A11+ Wi-Fi (`SM-X230`, `gta11pwifixx`, Android 17 / API 37, 1920x1200
landscape) via `scripts/bash/smoke-android-physical.sh` and
`scripts/powershell/smoke-android-physical.ps1` (spec 0675). Clean install,
NativeActivity first frame, process/logcat checks, soft-keyboard text input,
touch editing and local persistence across force-stop/relaunch passed. The
remaining manual protocol rows below (IME preedit, TalkBack, unacknowledged
edit flush, offline conflict, history restore, export/backup restore) remain
open release gates and cannot be closed from an ADB smoke alone.

## Device and build prerequisites

- Physical Android tablet (preferably the Samsung Galaxy Tab A11+ or a similar
  large-screen device) with a real soft keyboard/IME and a screen reader such
  as TalkBack available.
- Debug or release APK built with `scripts/powershell/build-android.ps1` and its SHA-256
  recorded in `target/android/physical/summary.json`.
- An HTTPS self-hosted server reachable from the tablet; for a local test use a
  loopback `adb reverse tcp:8787 tcp:8787` tunnel and explicitly document that
  this is a development-only cleartext setup. Do not use plain HTTP over a
  shared network.
- USB debugging enabled and `adb devices -l` showing the tablet as `device`.
- Start from a clean install (`adb uninstall com.ionofnotes.app`) so storage
  and first-run behavior are exercised.

## Automated physical smoke (spec 0675)

Run against a USB-connected, unlocked tablet with USB debugging enabled:

```bash
bash scripts/bash/smoke-android-physical.sh --serial <serial>
pwsh -File scripts/powershell/smoke-android-physical.ps1 -Serial <serial>
# reuse an existing APK/install when needed:
bash scripts/bash/smoke-android-physical.sh --skip-build --keep-data
```

The script records `devices.txt`, `device.txt`, `apk.sha256`, `install.txt`,
`launch.txt`, `logcat.txt`, `first-frame.png` and `summary.json` under
`target/android/physical/`. It fails when no device is attached, install or
launch fails, the process dies, logcat contains startup/panic errors, or the
screenshot is empty/black (for example while the tablet is locked). Unlock the
tablet before running; the script wakes and dismisses the keyguard/swipes
once, then the caller verifies the first frame is not the lock screen.

Recorded 2026-12-29 evidence (`physical-smoke-captured`) on `SM-X230`
(`RXGL80HHHSP`, API 37, 1920x1200): debug APK `dist/android-arm64-v8a/ion-of-notes.apk`
(SHA-256 in `target/android/physical/apk.sha256`) installed cleanly, launched
NativeActivity (`Status: ok`, PID alive), rendered the Home workspace,
accepted touch focus and `adb shell input text "PhysicalCheck"` through the
tablet soft keyboard (`after-edit.png`), and preserved the edit after
`am force-stop` + cold relaunch (`after-restart.png`). Settings rendered
Preferences and the Server page with the failover guidance (`settings.png`,
`server-settings.png`). Logcat showed no `ionofnotes` panic or startup error.
The initial physical screenshot showed Android status/navigation bars over the
app chrome because target SDK 36 enforces edge-to-edge. `IonActivity.java`
now extends `NativeActivity`, reports `WindowInsets` safe-area insets to Rust
(`Java_com_ionofnotes_app_IonActivity_onInsetsChanged`), and the UI feeds them
into egui `safe_area_insets` so the title bar, sidebar and dialogs stay below
the status bar and above the navigation bar. The rebuilt APK was re-verified on
the same tablet. Remaining manual checks are listed in `summary.json` as
`manual_protocol_pending` (IME preedit, TalkBack, unacknowledged edit flush,
offline conflict, history restore and export/backup restore).

## Evidence collection

Use a fresh `target/android/physical/` directory and keep logs, screenshots
and a filled summary for every run:

```sh
adb devices -l > target/android/physical/devices.txt
adb -s <serial> shell getprop ro.product.model > target/android/physical/device.txt
adb -s <serial> shell getprop ro.build.version.release >> target/android/physical/device.txt
adb -s <serial> logcat -c
adb -s <serial> install -r target/android/ion-of-notes.apk
adb -s <serial> shell am start -W -n com.ionofnotes.app/com.ionofnotes.app.IonActivity
adb -s <serial> exec-out screencap -p > target/android/physical/first-frame.png
adb -s <serial> logcat -d -v threadtime > target/android/physical/logcat.txt
```

Capture `logcat` after each failure and record the exact steps, timestamps,
device model, Android API level, IME name, server URL scheme and whether the
workspace was local or connected. Screenshots use `screencap`; never leave a
test that overwrites the live conlang workspace.

## Required checks

### 1. First run, storage and login

- Launch the APK, choose a local workspace, create a page and a block, force-stop
  the app, relaunch and verify the page and settings survive.
- Connect to the HTTPS server with a test account, verify login and workspace
  load, then terminate the process and verify the remembered session and
  workspace open again without losing the page list.
- Record storage paths and confirm the app data directory is the internal data
  directory, not external shared storage.

### 2. Unicode, IPA and constructed script

- Type IPA characters (for example `ŋ`, `ʔ`, `ə`, combining diacritics) and
  characters from a constructed script in a block.
- Exercise IME composition/preedit: start a word, change candidates, commit,
  then rotate the tablet while the keyboard is visible. Record whether the
  preedit, cursor position, selection and text survive.
- Verify cursor movement, selection handles, copy/paste and backspace/delete
  around combining characters and multi-codepoint graphemes.
- Attach a screenshot of the keyboard and the committed text.

### 3. Touch, keyboard and layout

- Verify every primary action (sidebar page open, page actions, block edit,
  Save/status, settings) is reachable with touch and has a touch target of at
  least 44 logical pixels.
- Open the soft keyboard; verify the focused block remains visible and the
  layout does not clip actions in landscape and after rotation.
- Repeat the main flow with a physical keyboard if one is available.

### 4. Accessibility

- Enable TalkBack and verify the page title, sidebar page links, block
  editor, Save/status region and main buttons have meaningful labels and roles.
- Verify focus order moves through the page and settings without trapping focus
  or announcing unnamed controls. Capture a TalkBack navigation recording or
  screenshots of focus rings.

### 5. Lifecycle and unacknowledged edit recovery

- Type an edit and immediately press Home/background before the save
  acknowledgement appears; return to the foreground and verify whether the
  pending edit was flushed, retained or surfaced as a recovery state.
- Force-stop the app while an edit is in flight, relaunch and verify the last
  acknowledged edit is intact and the recovery state is honest. Repeat with a
  deliberately stopped local server.
- Verify rotation and display-density changes during editing do not lose text.

### 6. Network, reconnect and history

- Disconnect Wi-Fi while the app is open, attempt an edit, reconnect and verify
  the reconnect/rebase result is visible and no text is silently lost.
- In a disposable workspace, change a page on another client while the tablet
  is offline, reconnect on the tablet and confirm the conflict/merge outcome
  matches the offline-conflict policy.
- Open page history, restore an earlier version and verify the restored content
  is present after restart.

### 7. Export, backup and recovery

- Export the workspace as Markdown/CSV and verify the files open on the tablet
  or can be pulled with `adb`.
- Back up the server workspace with `--backup-workspace`, restore into a fresh
  directory, point the tablet at the restored server and verify pages and media.
- Record the exact commands and evidence paths.

## Pass/fail summary

Fill this table in `target/android/physical/summary.json` and in the release
record:

| Check | Pass/Fail | Evidence | Notes |
| --- | --- | --- | --- |
| First run and local persistence | | | |
| HTTPS server login and restart | | | |
| IPA and constructed script input | | | |
| IME preedit and rotation | | | |
| Touch targets and layout | | | |
| TalkBack labels and focus order | | | |
| Unacknowledged edit flush/recovery | | | |
| Offline reconnect and conflict | | | |
| History restore | | | |
| Export and complete backup restore | | | |

Automated smoke covers first launch, touch/keyboard entry, local persistence
and system-bar safe-area layout on the physical tablet (spec 0675); see
[Android release readiness](android-release-readiness.md) (`docs/operations/android-release-readiness.md`) and
the manual rows above that still need evidence. Release approval remains **Deferred** until every row has
physical-device evidence and no data-loss or accessibility blocker remains. See
[Android release readiness](android-release-readiness.md) for the current
matrix and [Android build](android-build.md) for build commands.
