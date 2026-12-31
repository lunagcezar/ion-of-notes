# Spec 0742: Isolate upload maintenance and make creation atomic

## Purpose and scope

Close R25-02: `POST /api/v2/file_uploads` persisted expired-upload cleanup as
a separate workspace write before validating and creating the new upload. The
cleanup write could store the request's durable mutation outcome even when the
subsequent creation failed or validation rejected the request, so retries
returned 410 "committed" without the requested upload. Validation and capacity
checks now happen first, cleanup and creation share one workspace commit, and
the request outcome is recorded only with that effect.

## Evidence used

- R25-02 reproduction: expired upload cleanup succeeded, the second write
  failed, restart retry returned 410 and no new upload existed.
- Specs 0697, 0724, 0731, 0741 atomic outcomes and uncertain-commit recovery.

## Acceptance criteria

- **Given** an expired upload and a failed new-upload outcome write, **then**
  no durable request outcome is recorded and no partial upload is persisted.
- **Given** the failure is removed, **then** retrying the same key creates and
  persists the upload, prunes the expired record and replays after restart.
- **Given** invalid JSON or an inaccessible page, **then** validation fails
  before any cleanup write or outcome is recorded, and a corrected retry with
  the same key creates the upload.
- **Given** expired uploads, **then** capacity checks account for active
  pending uploads and cleanup plus creation commit in one workspace write.

## Test scenarios

- `tests/persistence.rs`:
  `upload_cleanup_never_records_a_creation_outcome_without_the_upload`
- Existing upload/comment/pruning suites.

## Plan and task list

1. Add the red SQLite async regression with a wrapper failing response-bearing
   outcome writes and a validation-error retry check.
2. Reorder validation before cleanup, compute active pending capacity, remove
   the separate cleanup write and commit cleanup + creation once.
3. Run persistence and upload tests; update docs/changelog/index.

## Verification

- Red: the failed creation returned 201 due to the cleanup outcome (and the
  original implementation could return 410 on retry without an upload).
- Green: persistence suite passes with no cleanup-only outcome, one durable
  upload after retry/restart and successful validation-error retry.
