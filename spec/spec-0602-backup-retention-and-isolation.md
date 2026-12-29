# Spec 602 — Backup retention, credential isolation and immutability guidance

## Scope and evidence

The Restic backup job can create snapshots, but without a retention policy it
grows without bound. Running `forget`/`prune` with the routine backup credential
also lets a compromised server or backup process delete history. This spec adds
a separate maintenance job using distinct admin credentials and documents which
repository backends can actually enforce immutability.

## Acceptance and tests

- Given the maintenance script, then it requires explicit admin repository and
  admin password-file variables and refuses to run from the routine backup
  credentials alone.
- Given valid admin credentials, then it runs repository integrity checking and
  `restic forget --tag ion-of-notes` with configurable
  `--keep-last 1 --keep-daily 14 --keep-weekly 8 --keep-monthly 12
  --keep-yearly 3 --prune`.
- Given invalid or non-positive retention values, then it fails before invoking
  Restic; the same job lock prevents concurrent backup/maintenance runs.
- Given the routine backup script, then it never invokes `forget` or `prune`
  and supports an explicit SFTP SSH command option with host-key checking.
- Given documentation, then it distinguishes writable SFTP from immutable
  targets (`rest-server --append-only`, object lock/versioning, protected NAS
  snapshots), explains the retention defaults and warns that the Restic
  repository password/recovery material must be stored off the server.
- Given the backup image, then it includes the maintenance script so operators
  can run retention separately from snapshot creation.

## Test scenarios

- Fake Restic test rejects maintenance without admin variables, then verifies
  `check`, `forget` policy flags, `prune` and staging/job lock behavior with
  custom retention env values.
- Invalid retention value test invokes no Restic command.
- Script drift test ensures the backup script has no `forget`/`prune` and
  supports the SSH command option; docs drift test checks the immutability
  matrix and policy defaults.

## Plan

Add `scripts/bash/backup-restic-maintenance.sh`, extend the backup script/profile
with optional `ION_OF_NOTES_RESTIC_SSH_COMMAND` handling, copy the maintenance
script into the backup image, document retention/backends/credential separation,
and cover the script and documentation contracts in `tests/backup_restic.rs`.
