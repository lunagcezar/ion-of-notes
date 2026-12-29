# Spec 601 — External Restic/SFTP backup job

## Scope and evidence

The production Compose stack produces a local workspace bundle, but an
off-host copy is required for disaster recovery. This spec adds a dedicated
backup job outside the server process. It reuses `--backup-workspace`, creates a
staged verified bundle, runs Restic against a configured repository (SFTP or
another Restic backend), and removes staging only after success. The server
never receives SSH/Restic credentials.

## Acceptance and tests

- Given `RESTIC_REPOSITORY`, a readable `RESTIC_PASSWORD_FILE` and writable
  staging, when `scripts/bash/backup-restic.sh` runs once, then it calls
  `ion-of-notes-server --backup-workspace`, verifies `COMMITTED`/manifest, runs
  `restic backup --tag ion-of-notes --host <host> <bundle>`, removes staging on
  exit and exits 0 only when both steps succeed.
- Given a missing repository/password or missing password-file permissions,
  then the job fails before invoking Restic and never prints secret contents.
- Given Restic failure, then the job exits non-zero, removes staging and leaves
  no success marker; a loop keeps running after a failed iteration.
- Given a concurrent invocation, then the job refuses overlapping runs using a
  job lock.
- Given the production backup image/profile, then the backup image includes
  the CLI and Restic/OpenSSH, runs non-root/read-only with `/data` read-only,
  mounts secrets for repository password and SSH material, and the docs give
  SFTP/known-hosts/key configuration and a local Restic smoke test.
- Given an opt-in Restic smoke, then a real local repository backup/restore
  round-trips the staged bundle when Restic is available in the environment.

## Test scenarios

- Unix integration test runs the script with a fake `restic` binary, verifies
  the staged bundle exists and is committed during the call, verifies args/tags/
  host, secret non-disclosure and staging cleanup; repeats with failing Restic.
- Script/config drift test checks Dockerfile backup stage, Compose profile and
  documentation markers on every platform.

## Plan

Add `scripts/bash/backup-restic.sh` with strict environment validation, umask 077,
job lock, temporary staging, cleanup trap, one-shot and loop modes; add a
multi-stage `backup` target in `Dockerfile` with Restic/OpenSSH and a
`restic-backup` Compose profile; add docs/env examples and `tests/backup_restic.rs`.
