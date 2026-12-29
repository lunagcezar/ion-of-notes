# Spec 366 - PostgreSQL incremental page history parity

Bring PostgreSQL collaboration history to parity with the SQLite incremental
`collab_versions` design: store page version snapshots in rows instead of
keeping the whole version history inside one JSON `collab` column, migrate
legacy PostgreSQL data once, and keep pruning/transaction semantics atomic.

## Purpose and scope

- Add a normalized PostgreSQL table for page version rows (page id, version
  number, encoded snapshot/actor metadata, timestamps) keyed uniquely like
  SQLite, written incrementally on history append/restore.
- On save, insert only new revisions and prune the oldest beyond the 50/page
  retention in the same transaction as workspace/collab metadata; reject/ignore
  identical retries per the established history consistency contract, and make
  conflicting version keys explicit errors (ADR-019).
- Migrate legacy JSON history once on first persist/startup without data loss;
  canonical load returns the same external version list (newest first, metadata
  and snapshots) as JSON/SQLite.
- Shared contract tests across JSON, SQLite and PostgreSQL prove identical
  history behavior; keep optional PostgreSQL feature gating and Docker-based
  opt-in tests.
- Out of scope: JSON adapter history format (spec 370), multi-node concurrent
  writer coordination, long-term history beyond retention.

## Evidence

- `src/store/sqlite.rs` implements incremental `collab_versions` rows with
  legacy JSON migration, pruning and explicit encoding errors (specs 286,
  291–296); `src/store/postgres.rs` still stores `collab` as one JSON document.
- `docs/adr/adr-019-history-consistency.md`, `docs/security/persistence-integrity.md` and
  shared contract suites (`tests/collab_store.rs`, `tests/sqlite_store.rs`,
  `tests/postgres_store.rs`) define history expectations.
- Docker is available in the development environment for PostgreSQL tests.

## Acceptance criteria

- Given a PostgreSQL workspace with page history, when a page is edited and
  persisted, then only new version rows are inserted (no full history rewrite)
  and workspace/collab metadata commits atomically in the same transaction.
- Given more than 50 versions for a page, when a new version is recorded, then
  the oldest versions beyond the limit are deleted atomically while the latest
  version remains restorable.
- Given a legacy PostgreSQL database with history inside the `collab` JSON
  document, when opened/migrated, then all existing versions load identically
  and are normalized without loss; a second migration is a no-op.
- Given an identical retry of a version save, then it does not duplicate rows
  or fail; given a conflicting revision key, then the save is rejected/reported
  per the shared contract and no partial history changes persist.
- Given a concurrent read/save, when the reader loads metadata and versions,
  then it observes one consistent snapshot (transaction/locking as with SQLite
  spec 292).
- Given snapshot encoding fails, when saving history, then the error propagates
  and no empty/garbled snapshot row is persisted.
- Given the shared history contract test suite, when run against PostgreSQL
  (opt-in/Docker), then it matches JSON/SQLite semantics and existing tests pass.

## Test scenarios (written before implementation)

1. `tests/postgres_store.rs` (opt-in): schema/row storage, incremental insert
   count/row ids, prune at retention, legacy JSON migration, conflicting and
   duplicate revision keys, rollback on error.
2. Shared `tests/collab_store.rs`/contract suite expanded to cover history
   across all three adapters; conditional PostgreSQL execution with env URL.
3. `tests/sqlite_store.rs`/`tests/collab.rs`: regression on restore/prune/order.
4. Migration test from spec 365 legacy fixtures including history data.

## Design

- Mirror the established SQLite schema/semantics in PostgreSQL with
  adapter-native types; keep the `CollabStore` port unchanged and move
  history encoding/validation into a shared helper where possible.
- Add migration from spec 365; legacy JSON parse failure must not wipe history.
- Update `docs/data-model.md`, `docs/security/persistence-integrity.md`,
  `docs/operations/deployment.md` and test scripts.

## Plan

- [ ] Write failing PostgreSQL history/migration/retry/prune tests using
  Docker PostgreSQL.
- [ ] Add schema migration and PostgresStore history operations/transactions.
- [ ] Extend the shared contract suite and legacy migration path.
- [ ] Update docs and run SQLite + opt-in PostgreSQL gates.

## Verification

- PostgreSQL opt-in tests pass against Docker; normalized rows, migration,
  prune, retry/conflict and transactional consistency match SQLite/JSON
  contracts; no history payload remains in the JSON column after migration.
