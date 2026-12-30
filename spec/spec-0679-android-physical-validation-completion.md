# Spec 0679: Android physical validation completion and offline sync fixes

## Purpose and scope

Finish the physical Android validation protocol on the connected Samsung Galaxy
Tab A11+ Wi-Fi (`SM-X230`, Android 17 / API 37) and fix the real defects found
while exercising the remaining rows:

- Unicode IPA/constructed-script IME preedit, commit and rotation.
- Soft-keyboard safe-area/IME inset handling and keeping the focused block
  visible above the keyboard.
- Remembered server session restoration on Android cold start.
- Workspace export on Android to an app-specific external directory that can
  be pulled with `adb`.
- Unacknowledged edit flush and force-stop durability.
- Offline reconnect retry, structural CRDT retry and non-overlapping conflict
  merge without overwriting concurrent remote edits.
- Windows Docker packaging PATH/cleanup/archive handling.
- Honest documentation of remaining external blockers (TalkBack/accessibility
  architecture and independent cryptographic audit).

## Evidence used

- Physical device: `SM-X230` (`RXGL80HHHSP`), 1920x1200, Android 17.
- Evidence directory: `target/android/physical/` (screenshots, logs, exported
  files, summaries).
- Server test workspace backed by SQLite at `/tmp/ion-physical/server.sqlite3`
  with `adb reverse tcp:8787 tcp:8787`.

## Acceptance criteria

### Android IME and keyboard layout

- **Given** a text block focused on Android, **when** the soft keyboard opens,
  **then** the window safe area excludes the keyboard inset and the focused
  block is scrolled above the keyboard.
- **Given** the keyboard is open, **when** the user presses Back and taps the
  focused block again, **then** the keyboard reopens and stays open.
- **Given** a test IME committing IPA and constructed-script text, **when** the
  text is preedited, rotated and committed, **then** the preedit survives
  rotation and the committed glyphs render correctly.
- **Given** the keyboard is open, **when** the user types with Gboard,
  **then** the text is visible and the app does not oscillate show/hide.

### Cold start and export

- **Given** a remembered server session, **when** the Android app cold-starts,
  **then** it resumes the saved server session and workspace.
- **Given** Settings → Workspace → General → Export content, **when** tapped
  on Android, **then** Markdown files are written under the app-specific
  external files directory and can be pulled with `adb`.
- The server export API also returns Markdown and People CSV files.

### Physical protocol checks

- **Given** an edit followed by Home/background or immediate `force-stop`,
  **when** the app returns, **then** the edit is retained.
- **Given** the server is stopped, **when** an edit is made and the server is
  restarted, **then** the edit retries and syncs without losing text.
- **Given** the tablet is offline and edits a block while another client edits
  a different block or non-overlapping position, **when** it reconnects,
  **then** both edits merge on the server and in the tablet UI.
- **Given** page history with earlier versions, **when** an earlier version is
  restored, **then** the restored content persists after force-stop/relaunch.
- **Given** a workspace backup bundle with uploads, **when** restored into a
  fresh data directory and served, **then** the tablet loads the pages and
  media bytes match the backup.
- **Given** TalkBack is enabled, **then** the limitation is recorded honestly:
  NativeActivity/egui exposes only generic views without semantic labels; this
  remains an accessibility release blocker.

### Offline CRDT retry and merge

- **Given** a remote text CRDT update fails, **when** the network recovers,
  **then** the same update is retried through CRDT (not a whole-page REST
  PATCH that could overwrite concurrent remote edits).
- **Given** a structural CRDT update fails, **then** the optimistic baseline
  is restored and the edit is retried until saved.
- **Given** a retried text update succeeds, **then** the client performs a CRDT
  sync so concurrent remote merges appear in the local UI.
- **Given** a failed update later succeeds, **then** the retry error clears.

### Windows packaging

- **Given** `scripts/bash/package-windows.sh --docker` or the PowerShell
  counterpart on Linux, **when** packaging completes, **then** the command
  exits successfully, writes the zip archive under `dist/`, and cleans the
  container output directory even when files are root-owned.

## Test scenarios

- `tests/remote.rs`: `remote_crdt_update_failure_is_retried_until_saved`,
  `remote_structural_crdt_update_failure_is_retried_until_saved`,
  `remote_offline_text_edit_merges_with_concurrent_remote_edit`.
- `tests/android.rs`: IonActivity insets/IME/external export bridge, Android
  keyboard/inset/export source guards and physical validation evidence.
- `cargo test --all-targets`, `cargo clippy --all-targets -- -D warnings`,
  `cargo fmt --check`, docs tests.

## Plan and task list

1. Add Android IME queue/JNI InputConnection overlay, deferred keyboard reopen,
   IME inset safe-area exclusion, focused-block scroll and clip guard.
2. Resume remembered server session on Android cold start.
3. Add Android external-files export path and verify via `adb pull`.
4. Exercise physical protocol rows and record evidence under
   `target/android/physical/`.
5. Fix remote CRDT failure retry, optimistic baseline rollback and post-retry
   sync; add integration tests.
6. Fix Windows Docker packaging PATH, cleanup and archive copy; verify.
7. Update docs, changelog, spec index and run the full gate.
