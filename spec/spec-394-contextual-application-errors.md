# Spec 394 — Contextual application error reporting

## Purpose and evidence

The sixth review (§8.3) observed that recovery and media operations collapsed
meaningful failure phases into single strings. Credential migration (spec-384)
and SQLite startup (spec-380) already carry phase context; backup/restore,
media staging and verification still needed a typed failure category that a
caller can inspect without parsing the display message.

## Acceptance criteria

- Given a backup or restore failure, when it is returned to the caller, then it
  retains the operation (`backup`, `restore`, `workspace backup`,
  `workspace restore`), the failure phase, a category such as missing source,
  existing target, invalid database, unsupported schema/format, missing content,
  integrity mismatch, staging failure or publication failure, and the underlying
  I/O error as its source.
- Given existing I/O-oriented callers, when they use the error's `kind()`, then
  the matching `std::io::ErrorKind` is preserved.
- Given a backup/restore error, when it is displayed, then the message names
  the operation and phase and retains the underlying detail.
- Given a media staging failure, when it is returned, then the staging phase
  (validation, root, session, stage, write, marker or sweep) is inspectable and
  the I/O kind is preserved.
- Failed restore/backup operations continue to leave no target or staging
  artifact behind.

## Test scenarios (written before implementation)

- `tests/release.rs` — `operation_errors_keep_operation_phase_and_classification`.
- `tests/media.rs` — extended `rejected_or_failed_media_staging_leaves_no_files`.
- Existing restore validity, workspace bundle and staging lifecycle tests.

## Design

Add `OpsError` with `OperationKind`, `OpsPhase` and `OpsErrorKind` in
`src/ops/error.rs`; backup and restore APIs return it directly while keeping a
`kind()` compatibility projection and an `Error::source()` chain. Workspace
bundles map each staging, verification, upload-copy, manifest and publication
step to its phase. Media staging keeps its `io::Result` API and wraps failures
in an inspectable `StagingError` with `staging_error(&io::Error)` returning the
phase.

## Plan / tasks

- [x] Add structured backup/restore error types and map each phase.
- [x] Add contextual media staging errors without changing I/O kinds.
- [x] Add regression tests for operation, phase, category and source.
- [x] Update the review ledger and commit the spec.

## Verification

- Green, `cargo test --locked --test release --test media` — 11 passed across
  both suites.
- Limitation: cleanup errors during the best-effort staging-directory drop are
  still logged as warnings rather than attached to the returned failure, since
  Rust drop glue cannot return a secondary error; failed-operation artifacts
  were verified removed by the existing restore tests.
