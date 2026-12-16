# Spec 286 — Store SQLite page versions incrementally

## Purpose and evidence

Spec 285 measured the real save path: a single collaboration JSON column
containing 32 revisions of a 5,000-block page made SQLite cold persists take
3,124.8 ms and warm persists 837.4 ms for a 125,235,200-byte database. The
external version contract and retention limit must stay unchanged while new
revisions avoid re-encoding the entire history document.

## Decision and compatibility

- SQLite stores page versions in a normalized `collab_versions` table; the
  main `collab` document keeps collaboration metadata with an empty versions
  array.
- Loading a legacy database with versions only in `collab.json` returns those
  versions unchanged. The first persist migrates them into rows in the same
  transaction; no destructive rewrite occurs during load.
- Version rows keep insertion order with an autoincrement id, retain the
  50-per-page policy and delete pruned rows in the same transaction.
- Snapshot encoding failures propagate through the version write; they are
  never stored as empty snapshots.
- The JSON adapter keeps the whole-document format; incremental storage is
  intentionally scoped to SQLite first.

## Acceptance criteria

- Given a collaboration state with page versions, when it is persisted in
  SQLite, then the metadata document contains no snapshot and each version is
  a row in `collab_versions`.
- Given a second persist after one new revision, then existing rows keep
  their ids and only the new revision is inserted; pruning deletes removed
  rows.
- Given a legacy SQLite collaboration document with versions, then loading
  returns the same state and the next persist migrates rows with an empty
  metadata versions array.
- Given a restarted SQLite store, then loaded versions equal the saved
  versions and the newest revision restores its page.

## Test scenarios

`collaboration_versions_persist_incrementally_and_migrate_legacy_json` in
`tests/sqlite_store.rs` covers round-trip equality, metadata separation,
existing row id stability, pruning, legacy fallback and migration. The
existing SQLite round-trip, snapshot, page and block suites guard the shared
write paths.

## Results (spec-285 fixture, release run)

| Operation | Before | After |
| --- | ---: | ---: |
| SQLite database | 125,235,200 B | 111,796,224 B |
| SQLite cold history persist | 3,124.8 ms | 2,444.6 ms |
| SQLite warm history persist | 837.4 ms | 226.1 ms |
| SQLite history load | 645.9 ms | 284.6 ms |

The JSON adapter still writes its full history document (cold 1,191.7 ms,
warm 758.1 ms in this run). The default Cargo suite and opt-in release
benchmark passed.
