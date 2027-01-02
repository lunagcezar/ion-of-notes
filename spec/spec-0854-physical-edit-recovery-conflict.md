# Spec 0854: Physical Android pending-edit, recovery and conflict validation

## Purpose and scope

Close the R33 physical validation gap. Add an automated physical protocol for
the SM-X230 tablet that connects the current Android APK to a disposable
self-hosted server through `adb reverse`, edits the Home text block through the
real soft keyboard/IME, verifies pending-edit durability across immediate
force-stop and background/resume, then cuts the tablet transport with a
controllable loopback TCP proxy, performs an offline tablet edit and a
non-overlapping remote server edit, restores transport and verifies the
offline update retries and merges on both server and tablet UI.

## Evidence used

- R32 physical lifecycle revalidation covered clean install, first frame,
  background/resume, rotation and cold force-stop, but did not re-exercise
  pending edit flush/recovery and offline/remote conflict merge on the current
  package.
- Historical specs 0679/0687 protocol rows and the R33 focus on physical
  validation of pending edits, recovery and conflicts.

## Acceptance criteria

- **Given** a clean install of the current APK, **then** the script completes
  first-run local setup, switches to a disposable self-hosted server through
  Settings, and confirms remembered-session restore after cold relaunch.
- **Given** an edit typed through the real IME followed immediately by
  `am force-stop`, **then** the marker is persisted on the server and is
  visible on the tablet after cold relaunch.
- **Given** an edit followed by Home/background and resume, **then** the marker
  persists on the server and remains visible in the tablet UI.
- **Given** the tablet transport is stopped while the host server remains
  reachable, **when** the tablet edits and another client edits a different
  block, **then** the tablet edit is not yet on the server, and after transport
  returns the offline update retries and both markers merge on server and UI
  and survive a final relaunch.
- **Given** a run, **then** screenshots, OCR samples, server log and
  `summary.json` are preserved and runtime panics/startup errors fail the
  protocol; public evidence binding sanitizes device identifiers and paths.

## Test scenarios

- `tests/android.rs::android_physical_edit_protocol_script_covers_pending_recovery_and_conflict`
- `python3 scripts/android_physical_edit_protocol.py --serial RXGL80HHHSP --apk dist/android-arm64-v8a/ion-of-notes.apk --output target/android/physical/r33-edit-protocol`

## Plan and task list

1. Add the ADB/OCR/accessibility-tree physical protocol script with a
   disposable server and controllable loopback proxy.
2. Add the script/docs contract test and document the R33 physical protocol.
3. Commit, build the clean R33 package, run the protocol on SM-X230 and bind
   its sanitized evidence in the final R33 evidence record (spec 0858).

## Verification

- Script contract test passes and the protocol was exercised end-to-end on
  `SM-X230` (`RXGL80HHHSP`, API 37) during development; the clean-source R33
  package run is recorded in the R33 final evidence/ledger (spec 0858).
- Unrun external checks remain explicit: Windows-native installation,
  independent third-party cryptographic audit and environments outside the
  recorded host. Nothing in this spec claims those skipped/unrun checks passed.
