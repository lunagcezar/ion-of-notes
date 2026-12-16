# Spec 262 — Retry desktop catalog publication independently

## Purpose and evidence

Review finding R3-03 identified that a failed catalog publication can
survive after storage recovers because a clean editor skips edit commits.

## Acceptance criteria

- Given a rejected catalog write, when the storage path is available again,
  then retry publishes the same accepted snapshot without a document edit.
- Given a failed retry, then the last published catalog remains available and
  the pending snapshot and error remain visible for recovery.
- Given a close or connection change after catalog storage recovers, when
  pending saves are drained, then the catalog also reaches publication.

## Test scenarios

Exercise a real file-backed catalog with a parent path blocked by a file.
Remove the file, retry without a workspace argument and read back the
accepted snapshot from disk. Verify repeat failure leaves publication intact.
The desktop suite checks the normal save and departure wiring.

## Plan

- [x] Observe the missing catalog retry operation.
- [x] Retain the unpublished snapshot in the catalog and expose retry.
- [x] Wire recovery into the editor and departure flow.
- [x] Verify the file-backed regression and run the full suite.

The file-backed test first failed to compile because retry and error
inspection were missing. It passed with the pending publication in place,
along with the full Cargo suite.
