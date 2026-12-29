# Spec 474 - Backward-compatible schema v7 and N→N+1 rolling migration rehearsal

## Purpose and scope

Close the rolling-upgrade verification limitation recorded by spec 473. This
spec adds an additive PostgreSQL schema v7 migration that is compatible with
still-running v6 nodes, plus an independent container rehearsal that builds the
previous v6 server image from git revision `b3c920e` and the next v7 image from
the working tree, rolls one node at a time while mixed versions serve writes,
and records the results. It does not change the public API or Android work.

## Evidence

- Spec 473 ended with `Residual limitation: the rolling replacement used two
  tags of the same schema version, so cross-version N→N+1 migration rehearsal
  and physical Android device checks remain follow-up verification items.`
- The previous deployed multi-node version is commit `b3c920e` with PostgreSQL
  schema version 6. Its migration guard rejects a database newer than version
  6, and its content reads use `octet_length(bytes)::bigint`.
- Schema v7 adds derived `cluster_content_objects.size_bytes` metadata that
  avoids reading the full `bytes` value for length queries. A `BEFORE INSERT OR
  UPDATE OF bytes` trigger maintains the value so a still-running v6 node that
  writes only the original columns remains compatible; pre-migration rows keep
  `NULL` and fall back to `octet_length(bytes)`.

## Acceptance criteria

- Given a PostgreSQL schema v6 database with content rows, when the v7 server
  opens it, then migration v7 applies atomically, records version 7, adds a
  nullable `size_bytes` column and maintenance trigger, and does not require a
  table rewrite/backfill.
- Given a row written before migration, when a v7 node reads its length/range,
  then `COALESCE(size_bytes, octet_length(bytes)::bigint)` returns the exact
  original length and bytes.
- Given a still-running v6 node, when it inserts or updates a content row using
  only v6 columns, then the trigger populates `size_bytes` and v7 length/range
  reads remain exact; when the v7 node writes content, v6 `octet_length(bytes)`
  reads remain exact.
- Given an old v6 server started against a migrated v7 database, then startup
  fails closed with `database schema version 7 is newer than supported version 6`.
- Given `scripts/powershell/smoke-rolling-migration.ps1`, then it runs two v6 nodes,
  replaces node B with the v7 image, verifies mixed-version auth/pages/CRDT and
  media reads/writes from both old and new nodes, replaces old node A with the
  v7 image, verifies all acknowledged edits and both media digests, confirms
  the old v6 image refuses the migrated schema, and cleans up all resources.
- Given recorded evidence, then `docs/operations/multi-node.md`, spec/search docs, testing
  and deployment guides record the passing cross-version rolling rehearsal and
  remove the previous cross-version pending limitation.

## Test scenarios (written before implementation)

1. `tests/multi_node_postgres.rs`
   `postgres_schema_v7_migrates_v6_content_rows_and_keeps_old_writers_compatible`
   (opt-in PostgreSQL) downgrades a fresh database to v6 shape, inserts a
   pre-v7 content row, reopens to apply v7, asserts schema version 7 and the
   trigger, verifies fallback length/range for the old row, performs old-style
   insert/update writes, verifies new-style upserts, and checks old-style
   `octet_length` queries on v7 rows.
2. `tests/deployment.rs`
   `rolling_migration_rehearsal_script_covers_mixed_versions` guards the
   previous-ref build, v6/v7 schema checks, mixed-version writes, old-image
   rejection and cleanup, plus documentation links.
3. `tests/docs.rs`
   requires the multi-node guide to record the cross-version rehearsal and the
   updated residual limitations.
4. `pwsh -File scripts/powershell/smoke-rolling-migration.ps1` runs the independent
   two-stage rolling migration rehearsal and writes
   `target/rolling-migration/summary.json`.

## Design

- `src/store/postgres.rs`: migration v7 adds `size_bytes BIGINT`, creates the
  `cluster_content_size_bytes` trigger function and trigger, and records
  version 7; the version guard now supports v7.
- `src/cluster/postgres.rs`: content `len` uses
  `COALESCE(size_bytes, octet_length(bytes)::bigint)`; `put` keeps the same
  columns/upsert and relies on the trigger for derived metadata, preserving
  mixed-version compatibility.
- `scripts/powershell/smoke-rolling-migration.ps1`: builds previous image from
  `-PreviousRef` (default `b3c920e`) in a detached temporary git worktree and
  next image from the current tree, starts isolated PostgreSQL and Redis
  services with PostgreSQL content storage (to exercise schema v7 rows), runs
  the two-stage replacement with HTTP/CRDT/media assertions, records the schema
  summary and logs, and cleans up.

## Verification recorded (2026-12-21)

`pwsh -File scripts/powershell/smoke-rolling-migration.ps1` passed with PostgreSQL 16.16
and Redis 7.4.12:

| Check | Result |
| --- | --- |
| Previous v6 image from `b3c920e` (`sha256:12df61deb8248dcadafe4797f94df09787b9dce30c7078c44d2c38d250e4903c`) | Passed |
| Next v7 image from the spec 474 working tree (`sha256:9b0a485fe277284cffbae9f3ff634c6594a9e653a4f439a6cd445111a6511ffd`) | Passed |
| Two v6 nodes ready, schema 6, page/512 KiB media read by both and v6 CRDT convergence | Passed |
| Node B replaced with v7: schema 7, `size_bytes` column and trigger, untouched legacy row (`NULL`, fallback length/range) | Passed |
| Mixed v6→v7 and v7→v6 page writes | Passed |
| Cross-version media writes/range reads (384 KiB v7 upload, 192 KiB v6 upload, trigger-populated sizes) | Passed |
| Mixed-version CRDT REST replacement and state-vector convergence | Passed |
| Node A replaced with v7; all three media digests/bytes/ranges and final write read by both nodes | Passed |
| Old v6 image fails closed on schema 7 with the expected version error | Passed |
| Cleanup of containers, network, temporary worktree and built images | Passed |

The exact ids, digests and scenario log excerpts are recorded in
`target/rolling-migration/summary.json` and the adjacent node/guard logs
(ignored build artifacts).

## Plan / tasks

- [x] Write spec and failing integration/deployment assertions.
- [x] Implement migration v7 trigger/fallback and update adapter length query.
- [x] Add rolling migration container rehearsal script.
- [x] Run opt-in PostgreSQL v6→v7 migration test, full local gates and the
      independent container rehearsal.
- [x] Update docs, spec index, changelog, review ledger and readiness evidence.

Status note (2026-12-21/22, specs 475-502): the earlier v6→v7 rehearsal
evidence above remains preserved. Later schema migrations v8 (durable
publication identities), v9 (legacy backfill/runtime discovery), v10
(pending-aware identity retention timestamps) and v11 (collaboration snapshot
hashes) are covered by the dynamic rolling rehearsal in specs 496/501, which
passed schema 6→11 on clean commit `959b471` with retained and post-migration
previous-schema publication recovery plus an actively blocked old-schema write
rolled back during node replacement (see `target/rolling-migration/summary.json`,
ignored build artifact). The rehearsal derives current labels from source
rather than hard-coding schema versions.
