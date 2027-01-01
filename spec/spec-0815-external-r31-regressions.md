# Spec 0815: External PostgreSQL/Redis and Linux+Android R31 failover verification

## Purpose and scope

Verify R31 persistence, revision, structural-persistence and confirmation
changes against real external services and the physical Android tablet. Run the
disposable PostgreSQL 16 + Redis 7 smoke suite (including the new shared
structural adapter conformance), and extend/re-run the Linux desktop node +
Android tablet server-node rehearsal over the same shared PostgreSQL/Redis.
The rehearsal proves Redis shared rate keys exist while both nodes serve the
same session and that stopping the Linux desktop node keeps the Android server
ready and accepting writes, with the restarted desktop observing them.

## Evidence used

- R31 multi-node test fixture now refreshes page edit tokens after full
  workspace replacement because spec 0796 advances edit revisions on every
  content change.
- New spec 0806 PostgreSQL structural conformance test.
- `scripts/smoke_android_node.py`, physical `SM-X230` serial `RXGL80HHHSP`.

## Acceptance criteria

- **Given** disposable PostgreSQL/Redis containers, **then**
  `smoke-external.sh` passes postgres_store (including expanded transactional
  and structural conformance), multi_node_postgres, redis_limits and external
  Docker image `/ready`.
- **Given** Linux desktop and Android tablet server nodes over shared
  PostgreSQL/Redis, **then** cross-node auth/logout, pages, CRDT, media,
  Redis shared rate keys and both single-node outage/recovery directions pass.
- **Given** the Linux desktop node is stopped, **then** the Android node stays
  ready, accepts a write, and the restarted Linux node returns that write.
- **Given** physical validation, **then** record device serial/model/API,
  binary hashes and output paths without claiming independent crypto audit.

## Test scenarios

- `bash scripts/bash/smoke-external.sh`
- `bash scripts/bash/smoke-android-node.sh --serial RXGL80HHHSP --profile debug`
- `tests/multi_node_postgres/persistence.rs::postgres_cross_node_matrix_preserves_state_across_unrelated_writes_and_restart`

## Plan and task list

1. Update external cross-node fixture to consume post-replacement edit token
   returned by the server.
2. Add Redis shared key assertion to Linux+Android rehearsal.
3. Run both external suites on PostgreSQL/Redis/Docker and physical tablet.
4. Record evidence and commit docs.

## Verification

- Green `smoke-external.sh`: postgres_store 4, multi_node_postgres 53,
  redis_limits 1 passed; external-feature image built and reached `/ready`;
  final output `External PostgreSQL/Redis smoke passed.`
- Green Linux+Android rehearsal on `SM-X230` (`RXGL80HHHSP`): two nodes ready;
  Redis 2 shared `ion:rate:*` keys; cross-node auth/pages/CRDT/media passed;
  Android offline Linux serves and Android recovers restart write; Linux
  desktop offline Android serves and restarted Linux recovers Android write;
  final `LINUX + ANDROID MULTI-NODE SMOKE PASSED`, summary at
  `target/android-node/summary.json`.
