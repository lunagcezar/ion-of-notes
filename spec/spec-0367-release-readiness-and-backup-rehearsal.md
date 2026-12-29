# Spec 367 - Release readiness and backup/restore rehearsal automation

Turn the manual release/operations checklist into an executable, reproducible
rehearsal: preflight checks for secrets/TLS/configuration and a tested
backup→restore path for the self-hosted persistence, with documented recovery
procedures. Docker is available locally for container-level verification.

## Purpose and scope

- Document a concise operational checklist covering owner password/secrets
  files, TLS/reverse proxy/trusted proxy settings, database/store choice and
  permissions, health/readiness/metrics and upgrade/migration prerequisites.
- Add an executable preflight command/script or test that validates a
  deployment configuration (presence/permissions of secrets, HTTPS/public URL
  settings, refused insecure production defaults) without printing secret
  values.
- Automate a backup and restore rehearsal for SQLite (primary self-hosted store)
  and the Docker volume layout: quiesce/snapshot safely (WAL/checkpoint or
  backup API), copy, restore into a fresh location/container, start the server
  and verify workspace/auth/history round trip; optionally verify PostgreSQL
  backup/restore via Docker.
- Add an opt-in smoke test/script (documented command) and wire it so it can
  run in CI/nightly where Docker exists; keep it out of the fast default gate if
  slow.
- Out of scope: hosted backup service, continuous replication, key rotation
  automation, external security audit execution.

## Evidence

- `docs/review-response.md`, the product review, and the pending list state
  that the release checklist (secrets, TLS, tested backup/restore) is manual.
- `docs/operations/deployment.md` documents Compose/Caddy, secrets, SQLite volume and
  PostgreSQL/Redis options; `scripts/powershell/smoke-docker.ps1` / `scripts/powershell/smoke-external.ps1`
  exist as opt-in smokes; `.github`/CI workflows cover quality/release.
- Current stores: JSON/SQLite (`JsonStore`, `SqliteStore`) plus optional
  PostgreSQL; SQLite uses WAL/transactions with a `SnapshotStore`.
- Docker is enabled in the development environment.

## Acceptance criteria

- Given a candidate deployment configuration, when the preflight check runs,
  then it fails with clear non-secret messages for missing/weak owner secrets,
  insecure bind/TLS or public URL misconfiguration, unreadable secret files and
  unsafe permissions; valid configuration passes.
- Given a running server/volume with workspace pages, accounts/sessions and
  version history, when the backup procedure creates a backup (after required
  flush/quiesce), then the backup can be restored into a fresh directory/
  container and the server starts, serves the same data and accepts the
  existing session/login.
- Given a restore, when compared against the pre-backup state, then page
  content, blocks, shares, sessions and history match; a fresh edit after
  restore persists and survives another restart.
- Given a backup/restore failure or corrupt backup, when the rehearsal runs,
  then the failure is detected/reported and the original data directory remains
  untouched/usable.
- Given the documented checklist, every item is either covered by an automated
  check/test or explicitly marked manual with its verification command; no
  secrets are logged in output/artifacts.
- Given Docker is available, the smoke script runs the containerized restore
  rehearsal end to end; documentation includes the exact command and its
  opt-in/CI status.

## Test scenarios (written before implementation)

1. Preflight tests (Rust integration or script test): missing/weak secrets,
   insecure production defaults, bad permissions, valid config; redaction.
2. SQLite backup/restore integration test using a temporary workspace:
   create data → backup → restore to new path → start/reopen → verify workspace,
   accounts/session and history; edit after restore.
3. Opt-in Docker smoke script (`scripts/smoke-backup-restore.*`): compose/volume
   backup, restore to fresh volume, health/readiness/data check; failure case
   with corrupt archive.
4. `tests/deployment.rs`/docs checks: checklist references match scripts/env
   names and docs contain no secret values.

## Design

- Prefer a shell/PowerShell-free POSIX script plus a Rust opt-in test where
  portable; provide PowerShell wrapper for Windows parity as existing scripts
  do. Use SQLite backup/checkpoint semantics rather than copying a live WAL
  without coordination.
- Keep config validation close to server startup so behavior matches runtime,
  but allow running preflight standalone before deploy.
- Update `docs/operations/deployment.md`, `docs/security/security-hardening.md`,
  `docs/security/persistence-integrity.md` and `docs/testing.md` with commands and
  manual-vs-automated status.

## Plan

- [ ] Write failing preflight and SQLite backup/restore tests.
- [ ] Implement preflight checks and backup/restore script/library path.
- [ ] Add Docker restore rehearsal (and optional PostgreSQL restore check).
- [ ] Update docs/checklist and run local tests/Docker rehearsal.

## Verification

- Preflight and backup/restore tests pass; Docker rehearsal succeeds locally;
  failure cases preserve original data; docs checklist maps every item to a
  command or explicit manual step; no secrets printed.
