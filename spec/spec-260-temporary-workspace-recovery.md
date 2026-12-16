# Spec 260 — Explicit temporary workspace recovery

## Purpose and evidence

Review finding R3-01 and ADR-018 identify startup recovery that uses a
memory-only store but can still present a durable save confirmation.

## Acceptance criteria

- Given unreadable workspace, catalog or collaboration data, when opening
  the desktop, then it preserves the original files and opens an explicitly
  temporary editor without publishing durable save acknowledgments.
- Given unexported temporary edits, when closing or retrying storage, then
  the editor keeps the edits until the user exports a recovery copy or
  explicitly chooses to close and discard them.
- Given a successful retry with no unprotected edits, when the original
  storage opens, then the editor returns to the persistent workspace.
- Given an export destination that already exists, then the recovery copy
  returns an error and preserves the destination.

## Test scenarios

Open actual corrupt local profile files through DesktopSession, exercise
temporary edit submission and the recovery-copy interface. Drive the real
eframe view headlessly for the startup banner, temporary edit and close
warning. The application tests exercise disk adapter wiring directly.

## Plan

- [x] Observe failure to distinguish temporary and durable storage.
- [x] Represent temporary mode and gate persistence and session changes.
- [x] Add recovery export, retry and explicit close confirmation.
- [x] Run the full suite.
