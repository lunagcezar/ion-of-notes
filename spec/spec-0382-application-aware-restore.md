# Spec 382 — Application-aware SQLite restore

## Purpose and evidence

Resolve sixth-review finding R6-03. The database-only restore currently opens
the backup with a creation-capable SQLite API and accepts any SQLite database
passing `integrity_check`. A failed copy can also leave a shared `restore.tmp`
file. Validate the application data before publishing a fresh destination.

## Acceptance criteria

- Given a missing, empty, unrelated or unsupported backup, when restoration
  runs, then it rejects it with a diagnostic and does not create the source or
  the target.
- Given inconsistent page or block hierarchy data, when a compatible backup
  is verified, then the verifier identifies the inconsistent relationship.
- Given a backup depending on external uploads, when restoration runs, then
  the complete bundle validates its upload bodies. A database-only restore
  directs the operator to the complete recovery path.
- Given failure during staged recovery or publication, when the operation
  returns, then it removes its own staging files and preserves an existing target.

## Test scenarios

- Restore missing, empty, unrelated, newer-schema, missing-record and
  inconsistent-reference fixtures through the public restore entry point.
- Restore a valid backup with an unrelated legacy staging filename present.
- Reject a source dependent on a SQLite journal and verify that restoring a
  closed database creates no SQLite sidecar files at the source.
- Reuse the release suite's whole-bundle recovery through the shipped binary.

## Plan

- [x] Reproduce invalid acceptance and staging interference.
- [x] Validate SQLite and workspace structure read-only and publish a verified
  staged file without overwriting an existing destination.
- [x] Verify and document single-file and bundle recovery.

## Verification

- Red, `cargo test --locked --no-default-features --test release sqlite_restore_`
  — both tests failed. The database-only command accepted a nonexistent backup
  and consumed the pre-existing `restore.tmp` from another operation.
- Red during verification, `cargo test --locked --no-default-features --test release`
  — direct SQLite access to the source left WAL and shared-memory sidecars.
- Red, `cargo test --locked --no-default-features --test release sqlite_restore_requires_a_standalone_snapshot`
  — recovery accepted an active database with a journal.
- Green, `cargo test --locked --no-default-features --test release` — six
  passed, including both recovery modes and cleanup after a publication failure.
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 469 core
  tests, 187 desktop tests and Markdown validation passed.
