# Android physical tablet validation protocol (specs 0586, 0675, 0679 and 0680)

Status: **Physical protocol exercised with evidence; only the independent
third-party cryptographic audit remains external** on a connected Samsung
Galaxy Tab A11+ Wi-Fi (`SM-X230`, `gta11pwifixx`, Android 17 / API 37,
1920x1200 landscape).

Spec 0675 established automated physical smoke (`physical-smoke-captured`)
via `scripts/bash/smoke-android-physical.sh` and
`scripts/powershell/smoke-android-physical.ps1`. Spec 0679 completed the
remaining protocol rows on the same tablet: Unicode/IPA and constructed-script
IME preedit/commit and rotation, soft-keyboard inset and focused-block scroll,
remembered server session cold start, background/force-stop edit durability,
offline retry, non-overlapping offline conflict merge, history restore,
Markdown/CSV export, complete workspace backup/restore and Windows Docker
packaging. Spec 0680 closed the TalkBack/accessibility blocker with the
AccessKit Android bridge (`src/ui/accessibility.rs`, `src/android.rs`,
`IonActivity.accessibilityHostView`): the NativeActivity surface now exposes
named roles, values, bounds and actions for page/sidebar/block/status/main
controls, settings and overlays, verified on the same tablet. The
**independent third-party cryptographic audit** remains the only external
blocker for the E2EE production disclaimer. The historical `spec 0675` rows
that still name `manual_protocol_pending` / remaining manual checks are
superseded by the spec 0679 and 0680 evidence tables below.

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
| TalkBack labels and focus order | Pass | `talkback-enabled.png`, `talkback-enabled.xml`, `talkback-status.txt`, `talkback-actions.log`, `talkback-instrumentation.txt`, `talkback-block-focus.png`, `talkback-block-focus.txt` | Spec 0680 AccessKit Android delegate exposes named page title, sidebar links, block editors/values, save status, buttons, settings tabs/rows and overlays. Physical TalkBack activation switched pages, opened/closed Settings and General rows, opened/closed Share, toggled a to-do checkbox and focused a block with the soft keyboard shown |
| Unacknowledged edit flush/recovery | Pass | `flush-after-return.png`, `force-stop-after.png` | Home/background flush and immediate `force-stop` retained edits on server and after relaunch |
| Offline reconnect and conflict | Pass | `offline-retry-edit.png`, `offline-retry-after.png`, `conflict4-tablet-offline.png`, `conflict4-after-reconnect.png` | Failed CRDT update retried automatically after server restore; non-overlapping offline/remote edits merged on server and tablet UI (`Server4` + `Tablet4`) |
| History restore | Pass | `history-dialog.png`, `history-restored.png`, `history-restored-restart.png` | Restored Version 3 from page actions, verified server rollback and persistence after force-stop/relaunch |
| Export and complete backup restore | Pass | `export-result.png`, `export/`, `export-api/files/People_all.csv`, `restored-server-tablet.png` | Android export wrote Markdown tree to app-specific external files and pulled via `adb`; server export included People CSV; `--backup-workspace`/`--restore-workspace` restored SQLite + uploads (24-byte MP4 matched byte-for-byte) and tablet loaded restored pages |

Automated smoke covers first launch, touch/keyboard entry, local persistence
and system-bar safe-area layout on the physical tablet (spec 0675). Spec 0679
recorded evidence for the remaining runtime rows; spec 0680 closed the
TalkBack/accessibility row. See
[Android release readiness](android-release-readiness.md)
(`docs/operations/android-release-readiness.md`). Release approval remains
**Deferred** only until the independent third-party cryptographic audit is
resolved. See [Android build](android-build.md) for build commands.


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

**Remaining release blocker:** the independent third-party cryptographic
audit. The pre-0680 TalkBack evidence (`talkback-window.xml`) is preserved as
history of the generic-view baseline; spec 0680 supersedes it.

## Spec 0680 physical TalkBack record

Captured on 2026-12-30 on the same `SM-X230` (`RXGL80HHHSP`, API 37,
1920x1200) with the debug APK `dist/android-arm64-v8a/ion-of-notes.apk`
rebuilt with `accesskit_android` 0.10 (`embedded-dex`; SHA-256 in
`talkback-apk.sha256`):

- **Semantic tree:** `uiautomator dump` (`talkback-enabled.xml`) shows
  `android.view.View`/`Button`/`EditText`/`CheckBox`/`Dialog` nodes with named
  content descriptions for the top bar, sidebar links, page title, block
  editors (values in `text`), `All changes saved`, settings tabs/rows and
  overlays. The status capture (`talkback-status.txt`) shows TalkBack bound and
  enabled with touch exploration active.
- **TalkBack actions:** an instrumentation harness invoked Android
  `ACTION_CLICK` on the virtual nodes through the app's accessibility delegate
  and recorded `talkback-actions.log` / `talkback-instrumentation.txt`:
  - Settings opened (`Close settings`, `Search settings`), switched to
    `General` (`Workspace name` row visible) and closed;
  - `Projects` page link switched the page and exposed the `Projects` title;
  - `Share` opened (`Close share`) and closed;
  - `Getting Started` to-do `Rename this page` toggled `checked=false` to
    `checked=true`;
  - `Projects` heading block activation focused the block and opened the soft
    keyboard (`talkback-block-focus.png`, `talkback-block-focus.txt`).
- **Keyboard reopen fix:** `show_keyboard_if_requested` now checks
  `egui_wants_keyboard_input()` before consuming the pending keyboard request,
  so an accessibility block activation requested before rendering is reopened
  on the next frame instead of being dropped.
- **Automated coverage:** `tests/accessibility.rs` verifies the tree content,
  action dispatch, settings/overlay/first-run/onboarding dialogs, focus order
  and unnamed-control absence; `tests/android.rs` guards the Java host view,
  AccessKit bridge wiring, keyboard-request ordering and evidence/docs.

## Spec 0695 packaged APK validation

Spec 0695 originally verified clean source commit `20e06fb` (APK
`d2f08275ad269e136a12b058363b3fde32048162ed163fcd6b511da326db144f`). After
spec 0696 fixed the REST snapshot CRDT ordering follow-up, the debug package
was rebuilt from clean source commit `3640ac2` and verified with
`scripts/package_manifest.py` for the directory, archive and a clean extracted
copy (`package-verification.txt`). The extracted APK SHA-256
`0336fb2a398c7f58be529b25279be6ec8dbff11dac392a8f5ace90f15f2428d9` was
installed on the same SM-X230 (`RXGL80HHHSP`, Android 17/API 37) and TalkBack
was re-enabled. Evidence:

- `package-talkback-tree.xml` — named page/sidebar/block/status/button nodes.
- `package-talkback-status.txt` — TalkBack enabled and bound.
- `package-talkback-actions.log` / `package-talkback-instrumentation.txt` —
  Settings/General/close, Projects switch, Share open/close, to-do toggle and
  block focus all passed.
- `package-talkback-focus.txt` — block focused with `mInputShown=true`.
- `package-talkback.png` — final screen capture.

The packaged APK, directory manifest/checksum and archive identify the same
tested artifact; no separately rebuilt APK was used for this validation.

**Remaining release blocker:** the independent third-party cryptographic
audit.

## R31 physical smoke (2027-01-01)

A fresh debug arm64-v8a package built from the R31 source was verified and
installed on `SM-X230` (`RXGL80HHHSP`, Android 17 / API 37). Clean install,
activity launch, process liveness, clean logcat and first-frame capture passed;
evidence is under `target/android/physical/r31/` with APK SHA-256
`568e62fc817a09bb0ad35939ff1af750f3bdfc232f6aaa9286ce344ff8009565`. Spec
0815 also recorded the same tablet as a server node over PostgreSQL/Redis with
desktop-node shutdown continuity. Windows native installation remains an
external check not executed here.


## R32 physical lifecycle revalidation (spec 0837)

The historical protocol rows above (IME/rotation, TalkBack, flush/recovery,
offline conflict, history restore, export and complete backup restore) were
completed on the same `SM-X230` tablet in specs 0679 and 0680. In R32 the
physical script gained `--protocol` to automate current-build lifecycle
revalidation: background/resume, portrait/landscape rotation and cold
force-stop relaunch with screenshot/logcat evidence, failing on empty frames
or runtime errors. The final R32 run is recorded in the R32 ledger/evidence
bundle together with the Linux+Android Redis/PostgreSQL operational recovery
rehearsal.


### R32 final physical run record

Current R32 debug APK `117f7f761850f9b4632ef9c2f8c027c123364405514061e784115ee6dcae4486`
(source code commit `f5265665`) was installed cleanly on `SM-X230`
(`RXGL80HHHSP`, API 37) and validated with `--protocol` under
`target/android/physical/r32-final/`: clean install, first frame, process
alive, clean logcat, background/resume, portrait/landscape rotation survival
and force-stop cold relaunch all passed, with lifecycle screenshots captured.
Historical protocol rows for IME/Unicode, TalkBack, unacknowledged edit
flush/recovery, offline conflict merge, history restore and export/backup
remain recorded from specs 0679/0680 on the same tablet. The final APK and
Android server binaries are hash-bound in the R32 evidence bundle.


## R33 physical edit, recovery and conflict protocol (spec 0854)

`scripts/android_physical_edit_protocol.py` automates the R33 physical rows on
the same `SM-X230` (`RXGL80HHHSP`, Android API 37) with a disposable self-hosted
server:

```sh
python3 scripts/android_physical_edit_protocol.py --serial RXGL80HHHSP \
  --apk dist/android-arm64-v8a/ion-of-notes.apk \
  --output target/android/physical/r33-edit-protocol
```

The script clean-installs the APK, completes first-run local setup, connects
through Settings to a disposable server on `127.0.0.1:8787` (bridged with
`adb reverse`) and verifies remembered-session restore after cold relaunch.
It then types unique markers through the real soft keyboard/IME:

- `R33Pend1` immediately followed by `am force-stop` must be persisted on the
  server and visible after cold relaunch.
- `R33Bg1` followed by Home/background and resume must be persisted and visible.
- `R33Off1` is typed while a controllable loopback proxy stops the tablet
  transport; the host server remains reachable for a non-overlapping remote
  edit `R33Remote1`. Restoring the proxy must retry the offline CRDT update and
  merge both markers on server and tablet UI, surviving a final relaunch.

Screenshots, OCR text, server log and `summary.json` stay under `target/` as
private diagnostics. Public evidence bundling (spec 0851) filters application
logs and removes serial/absolute host paths; raw system logcat is never
published. Runtime panics/startup errors in logcat fail the protocol. Checks
not executed in this environment (Windows-native installation and independent
third-party cryptographic audit) remain skipped or unrun and are not claimed.


### R33 final package physical run record

Clean final package APK
`9cf2f480cf0513f525ae69dd0547e8c9e51cceacd39128036d119e3fa56199b7`
(source commit `118b1b1a57e2b29416415950ceafeaf03cd1a56f`) was validated on
`SM-X230` (`RXGL80HHHSP`, API 37) under
`target/android/physical/r33-final/` and
`target/android/physical/r33-final-edit/`:

- lifecycle protocol: clean install, first frame, process alive, clean logcat,
  background/resume, rotation and cold force-stop relaunch passed;
- edit/recovery/conflict protocol: disposable self-hosted server + proxy,
  remembered session restore, IME pending edit across immediate force-stop,
  background/resume retention, offline queued edit, remote concurrent edit,
  server/UI merge and final relaunch passed (12 checks, `logcat_clean=true`).

Sanitized summaries and evidence are bound in the R33 final evidence run under
`evidence/118b1b1a57e2b29416415950ceafeaf03cd1a56f/9cf2f480cf0513f525ae69dd0547e8c9e51cceacd39128036d119e3fa56199b7/r33-final/`;
the raw target diagnostics stay private. Windows-native installation and
independent third-party cryptographic audit remain unrun external checks.
