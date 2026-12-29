# Spec 365 - Versioned schema migrations and adapter CI matrix

Replace startup `CREATE TABLE IF NOT EXISTS` with ordered versioned migrations
for SQLite and PostgreSQL, preserve upgrades from existing databases, and add
an adapter CI/local verification path using Docker PostgreSQL and Redis.
Docker is enabled in the development environment; the CI matrix should make
the optional adapters continuously tested.

## Purpose and scope

- Introduce a schema migration mechanism (schema version/ledger table, ordered
  SQL/Rust steps, transactional apply where supported, idempotent startup,
  concurrent-startup safety via transaction/lock/advisory lock).
- Provide migrations for existing SQLite and PostgreSQL tables, including an
  upgrade path for databases created by the previous `CREATE TABLE IF NOT
  EXISTS` schema with data preserved; fresh installs apply all migrations.
- Fail closed with a clear error if a database has a newer/unknown schema
  version or a migration checksum/order is invalid; never silently drop data.
- Add a CI job (and documented local script) with disposable PostgreSQL and
  Redis services that runs the opt-in adapter tests; keep Redis schema-free and
  documented.
- Out of scope: data backfills beyond schema needs (history normalization is
  spec 366), zero-downtime online migrations, sharding, ORM adoption.

## Evidence

- `src/store/postgres.rs` builds tables with `CREATE TABLE IF NOT EXISTS`;
  SQLite creates tables similarly in `src/store/sqlite.rs`.
- `docs/adr/adr-016-postgres-and-redis.md` records "no migration framework yet";
  review/performance roadmap lists versioned migrations and adapter CI as gaps.
- Existing opt-in tests require `ION_OF_NOTES_POSTGRES_TEST_URL` /
  `ION_OF_NOTES_REDIS_TEST_URL`; `scripts/powershell/smoke-external.ps1` already starts
  disposable containers.
- Docker engine is available for local PostgreSQL/Redis verification.

## Acceptance criteria

- Given a fresh SQLite or PostgreSQL database, when the store opens, then all
  migrations apply in order, the ledger records versions/checksums and the
  expected schema exists; reopening is a no-op.
- Given a legacy database created by the previous schema with existing
  workspace/auth/collab data, when opened by the new version, then it is
  upgraded in place without data loss and subsequent reads/round trips match
  pre-upgrade data.
- Given a migration fails partway, when the store opens, then the transaction
  rolls back (or SQLite equivalent restores the prior state), the process
  reports a startup/storage error and no half-migrated schema is left usable.
- Given two processes open the same fresh database concurrently, then exactly
  one applies each migration and the other waits/observes the applied version;
  no duplicate-object or race error escapes.
- Given a database with a newer schema version than the binary knows, when
  opened, then startup fails closed with an explicit error and does not modify
  the database.
- Given the CI matrix/workflow, when PostgreSQL and Redis services are
  available, then the adapter integration tests run and fail the job on
  regression; local Docker instructions from `scripts/smoke-external` run the
  same tests.

## Test scenarios (written before implementation)

1. `tests/sqlite_store.rs`/store tests: fresh apply, reopen, legacy fixture
   upgrade with data, failed migration rollback, unknown/newer version refusal.
2. `tests/postgres_store.rs` (opt-in/Docker): same migration matrix against a
   disposable PostgreSQL database, advisory-lock concurrent startup.
3. `tests/deployment.rs`: CI workflow contains the adapter matrix/job and
   documented env variables; default gate unaffected.
4. `tests/shared_limits.rs`/`tests/redis_limits.rs`: Redis opt-in test job
   still runs; no schema assumptions for Redis.

## Design

- Add a small shared migration runner with adapter-specific execution; keep
  ordered migration modules embedded in the binary (no external SQL files
  requiring runtime paths) and record version/checksum.
- PostgreSQL uses a transaction + advisory lock; SQLite uses an immediate
  transaction and `PRAGMA user_version` or a ledger table consistently.
- Keep migration SQL/DDL beside the adapter modules; tests assert migration
  coverage of every table in the schema. Update `docs/security/persistence-integrity.md`
  / `docs/operations/deployment.md`.

## Plan

- [ ] Write failing migration tests for fresh/legacy/failure/concurrent/newer.
- [ ] Implement migration runner and baseline migrations for SQLite/PostgreSQL.
- [ ] Add CI Docker services/job and document local commands.
- [ ] Update docs and run SQLite gate + opt-in PostgreSQL/Redis tests.

## Verification

- Migration tests pass on SQLite and Docker PostgreSQL; legacy data survives;
  CI/local matrix runs and passes; docs describe migration behavior and
  rollback/fail-closed rules.
