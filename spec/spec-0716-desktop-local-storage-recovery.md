# Spec 0716 — Recover desktop local storage

## Purpose and evidence

The desktop shows a temporary workspace and retry continues to fail when
SQLite rejects the existing local profile. The reported profile's database
was inspected read-only and SQLite returned `file is not a database`.

## Acceptance criteria

- Given a permanently unreadable SQLite database, when local storage fails,
  then the desktop shows the concrete error and offers to start a separate
  profile. It preserves the existing database and its upload directory.
- Given unexported temporary edits, when starting a new profile is requested,
  then the desktop keeps the draft available for export.
- Given a newly started profile, when the desktop restarts, then subsequent
  edits reopen from that profile. A temporary lock or permission failure
  still offers retry.

## Test scenarios and plan

1. Test an invalid SQLite file through DesktopSession, create a new profile
   and reopen a saved edit. Compare the original database and upload bytes.
2. Keep the recovery action in the existing temporary workspace banner and
   exercise that action with desktop input and a corrupt fixture.
3. Start the desktop with an isolated profile in a process smoke test.

## Verification

The session regression failed to compile before a recovery action existed.
It now reopens an edit from the separate profile and checks the original
database and uploaded file byte for byte. The UI regression opens the
temporary workspace and activates the recovery button.

The workspace all-targets suite, formatting and Clippy passed. The native
Linux binary was exercised with a corrupt fixture using
`ION_OF_NOTES_VISUAL_MATRIX=1 cargo test --locked --test screenshot capture_native_desktop_visual_matrix`.
This smoke test requires a desktop display, so the default suite skips the
process capture. The native screenshot showed the SQLite diagnostic and all
recovery actions. The server-only manifest still emits the existing unused
`url` dependency warning.
