# Spec 410 — Complete production backup profile and Compose recovery rehearsal

## Purpose and evidence

Resolve R7-02. The production backup profile copies only SQLite and omits
uploads; the recovery rehearsal injects a data-root variable the shipped
Compose files do not set. Readiness claims overstated coverage.

## Acceptance criteria

- The production backup profile produces a complete workspace bundle containing the quiesced SQLite database, upload directory, manifest and integrity data (or delegates to `ion-of-notes-server --backup-workspace`), never a database-only archive.
- Backup profile documentation warns that online SQLite-only copies are incomplete; restore requires the complete bundle.
- The recovery rehearsal exercises the shipped Compose configuration (or rendered Compose service settings), uploads real image/video bytes, removes the original storage, restores, restarts and verifies authenticated media bytes.
- Deployment tests reject a backup command that omits uploads or `--backup-workspace`, and readiness claims are limited to the configuration actually rehearsed.

## Test scenarios (written before implementation)

- `tests/deployment.rs` — backup profile completeness assertions.
- `scripts/smoke_backup_restore.py` — compose-based restore and media byte verification.

## Design

Use the existing complete workspace bundle CLI; run backups against a quiesced server or archive the full `/data` volume consistently. Update Compose backup profile and deployment/readiness docs.

## Plan

- [ ] Replace database-only backup profile with complete bundle backup.
- [ ] Update Compose recovery rehearsal to use shipped config and verify media.
- [ ] Add deployment tests and adjust readiness claims.

## Verification

- Green, `cargo test --locked --test deployment`.
- `compose.prod.yml` backup profile invokes `--backup-workspace` with the
  SQLite database and `/data/ion-of-notes/uploads`; no sqlite-only command.
- `scripts/smoke_backup_restore.py` renders/validates the shipped Compose
  configuration, starts the image without an `ION_OF_NOTES_DATA_DIR` override,
  restores the complete bundle into fresh storage and verifies media bytes.

## Follow-up verification (2026-12-20)

Rebuilt `ion-of-notes-server:local` from Dockerfile and ran the Docker
rehearsals successfully: `smoke_upload_persistence.py` verified video and image
bytes survive container recreation using the image's built-in `/data` root;
`smoke_backup_restore.py` validated the rendered Compose data-root/backup
profile, completed a complete bundle restore to a fresh volume and verified
authenticated media, history, accounts and a second backup.
