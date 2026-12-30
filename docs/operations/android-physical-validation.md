# Android physical tablet validation protocol (specs 0586, 0675 and 0679)

Status: **Physical protocol exercised with evidence; two release blockers
remain** on a connected Samsung Galaxy Tab A11+ Wi-Fi (`SM-X230`,
`gta11pwifixx`, Android 17 / API 37, 1920x1200 landscape).

Spec 0675 established automated physical smoke (`physical-smoke-captured`)
via `scripts/bash/smoke-android-physical.sh` and
`scripts/powershell/smoke-android-physical.ps1`. Spec 0679 completed the
remaining protocol rows on the same tablet: Unicode/IPA and constructed-script
IME preedit/commit and rotation, soft-keyboard inset and focused-block scroll,
remembered server session cold start, background/force-stop edit durability,
offline retry, non-overlapping offline conflict merge, history restore,
Markdown/CSV export, complete workspace backup/restore and Windows Docker
packaging. **TalkBack/accessibility remains a release blocker** because the
NativeActivity/egui surface exposes only generic Android views without semantic
labels; **independent third-party cryptographic audit** remains an external
blocker for the E2EE production disclaimer. The historical `spec 0675` rows
that still name `manual_protocol_pending` / remaining manual checks are
superseded by the spec 0679 evidence table below.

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
the same tablet. The original `summary.json` recorded those checks as
`manual_protocol_pending`; spec 0679 subsequently completed them with evidence
except TalkBack/accessibility, which remains a release blocker.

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
| First run and local persistence | Pass | `first-frame.png`, `after-edit.png`, `after-restart.png`, `summary.json` | Spec 0675 clean install and persistence |
| HTTPS server login and restart | Pass (loopback development tunnel) | `login-before.png`, `login-after.png`, `login-restart.png` | `adb reverse tcp:8787 tcp:8787` with documented development-only cleartext setup; remembered session restored on cold start after spec 0679 |
| IPA and constructed script input | Pass | `final-unicode-preedit.png`, `final-unicode-committed.png` | Test IME committed `ŋʔə · ᚦᛟᚱ` through Android `InputConnection`; IPA/runic glyphs rendered with system font fallbacks |
| IME preedit and rotation | Pass | `final-rotation-preedit-portrait.png`, `final-rotation-committed-landscape.png`, `gboard-rotation-portrait.png` | Preedit survived rotation with keyboard visible; Gboard hides on rotation while text/cursor survive; focused block stays above keyboard |
| Touch targets and layout | Pass | `ime-scroll-open4.png`, `after-back-full.png`, `ime-retap-open.png`, `settings-general-scroll.png` | Soft keyboard inset shrinks safe area, focused block scrolls above keyboard, Back hides and retap reopens IME |
| TalkBack labels and focus order | **Fail / release blocker** | `talkback-enabled.png`, `talkback-window.xml` | Android UI hierarchy exposes only generic `View`/`IonContentView` nodes with no semantic labels/roles; enabling TalkBack cannot navigate app content. Requires a separate accessibility architecture (AccessKit/GameActivity or Java accessibility provider) |
| Unacknowledged edit flush/recovery | Pass | `flush-after-return.png`, `force-stop-after.png` | Home/background flush and immediate `force-stop` retained edits on server and after relaunch |
| Offline reconnect and conflict | Pass | `offline-retry-edit.png`, `offline-retry-after.png`, `conflict4-tablet-offline.png`, `conflict4-after-reconnect.png` | Failed CRDT update retried automatically after server restore; non-overlapping offline/remote edits merged on server and tablet UI (`Server4` + `Tablet4`) |
| History restore | Pass | `history-dialog.png`, `history-restored.png`, `history-restored-restart.png` | Restored Version 3 from page actions, verified server rollback and persistence after force-stop/relaunch |
| Export and complete backup restore | Pass | `export-result.png`, `export/`, `export-api/files/People_all.csv`, `restored-server-tablet.png` | Android export wrote Markdown tree to app-specific external files and pulled via `adb`; server export included People CSV; `--backup-workspace`/`--restore-workspace` restored SQLite + uploads (24-byte MP4 matched byte-for-byte) and tablet loaded restored pages |

Automated smoke covers first launch, touch/keyboard entry, local persistence
and system-bar safe-area layout on the physical tablet (spec 0675). Spec 0679
recorded evidence for every remaining row except TalkBack/accessibility; see
[Android release readiness](android-release-readiness.md)
(`docs/operations/android-release-readiness.md`). Release approval remains
**Deferred** until the TalkBack accessibility blocker and the independent
cryptographic audit are resolved. See [Android build](android-build.md) for
build commands.


## Spec 0679 physical completion record

The following runs were captured on 2026-12-30 against the debug APK
`dist/android-arm64-v8a/ion-of-notes.apk` (SHA-256 recorded by the packaging
script) and a disposable SQLite server under `/tmp/ion-physical/`:

- **Keyboard and IME:** Android `IonActivity` reports IME insets in addition to
  system bars/cutouts, keeps the focused block visible above the keyboard,
  reopens the IME on tap after Back, and accepts `InputConnection`
  preedit/commit/backspace events through JNI. Test IME evidence:
  `final-unicode-preedit.png`, `final-unicode-committed.png`,
  `final-rotation-preedit-portrait.png`,
  `final-rotation-committed-landscape.png`.
- **Durability:** Home/background edit (`BGFlush1`) and immediate force-stop
  edit (`BGFstop1`) survived on server and after relaunch (`flush-after-return.png`,
  `force-stop-after.png`).
- **Offline retry and merge:** Stopping the server produced the retry banner;
  restarting it synced `OffFix1` (`offline-retry-edit.png`,
  `offline-retry-after.png`). While offline, a tablet edit and a concurrent
  server edit merged without loss (`conflict4-tablet-offline.png`,
  `conflict4-after-reconnect.png`).
- **History:** Version 3 restored from the page-actions dialog and remained
  after force-stop/relaunch (`history-dialog.png`, `history-restored.png`,
  `history-restored-restart.png`).
- **Export:** Settings → Workspace → General → Export content wrote
  `/storage/emulated/0/Android/data/com.ionofnotes.app/files/Workspace export`
  and `adb pull` retrieved valid Markdown; `/api/v2/export` also yielded
  `People_all.csv`.
- **Backup/restore:** `--backup-workspace` captured SQLite + uploads;
  `--restore-workspace` restored to a fresh data root; the restored server
  served all six pages and the uploaded MP4 matched byte-for-byte; the tablet
  loaded the restored server session (`restored-server-tablet.png`).
- **Windows packaging:** `scripts/bash/package-windows.sh --profile debug
  --docker` completed with exit 0, wrote
  `dist/ion-of-notes-0.1.0-x86_64-pc-windows-gnu-debug.zip`, and cleaned its
  container output directory (`target/windows-package.log`).

**Remaining release blockers:** TalkBack/accessibility semantics and the
independent third-party cryptographic audit. TalkBack evidence is preserved in
`target/android/physical/talkback-window.xml` and `talkback-enabled.png`; the
accessibility hierarchy has no content descriptions, labels or focusable app
controls.