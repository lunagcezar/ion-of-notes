# Spec 603 — Automated Restic restore drills, metrics and alerts

## Scope and evidence

A backup is only trustworthy when restoration is exercised. This spec adds a
first-class restore-drill operation that reads snapshots from a Restic
repository, restores a selected snapshot into an isolated temporary directory,
validates and restores the workspace bundle into a fresh destination, verifies
the restored SQLite database/uploads through the existing restore verifier and
records observable status/metrics for alerting.

## Acceptance and tests

- Given Restic snapshots tagged `ion-of-notes`, then the drill lists snapshots,
  selects the newest (`offset 0`) or an older snapshot (`ION_OF_NOTES_RESTORE_DRILL_OFFSET`),
  or accepts an explicit `ION_OF_NOTES_RESTIC_SNAPSHOT` id.
- Given a valid restored bundle, then the drill runs `restore_workspace`,
  re-verifies the database schema/revision and upload inventory, returns a
  report with snapshot id, schema version, workspace revision, upload count and
  duration, removes all temporary restore/staging directories, and exits 0 via
  `--verify-restic-backup`.
- Given a Restic failure, missing snapshot, malformed JSON or a tampered/missing
  upload/database in the restored bundle, then the drill fails non-zero, writes
  failure status/metrics when configured and still cleans temporary paths.
- Given `ION_OF_NOTES_BACKUP_STATUS_FILE` and/or
  `ION_OF_NOTES_BACKUP_METRICS_FILE`, then the drill atomically writes a JSON
  result (`success`, snapshot, revision, uploads, duration, timestamp, error)
  and Prometheus textfile metrics:
  `ion_of_notes_backup_restore_drill_success`,
  `ion_of_notes_backup_restore_drill_duration_seconds` and
  `ion_of_notes_backup_restore_drill_last_completed_timestamp_seconds`.
- Given deployment docs, then operators get a periodic cron/systemd/Compose
  example, recommended frequency (weekly), older-snapshot check, status/metrics
  files and alerting guidance (systemd `OnFailure`, monitoring alert on
  success=0/stale timestamp).

## Test scenarios

- Fake Restic integration test creates a real workspace bundle fixture, serves
  a two-snapshot JSON list, verifies newest/older/explicit selection and restore
  args, restored report values, temporary cleanup, JSON status and Prometheus
  metrics.
- Failure test returns a tampered restored bundle and verifies error, failure
  status/metrics and cleanup.
- CLI test invokes `ion-of-notes-server --verify-restic-backup` with fake Restic
  and verifies exit code/stdout/status file.

## Plan

Add `src/ops/backup_drill.rs` with environment configuration, Restic process
invocation, snapshot selection, safe temporary directories, restore/verification
reuse, JSON report and Prometheus/status file rendering; wire
`--verify-restic-backup` into CLI/main, document drills/alerts, add tests and
record docs/spec/changelog.
