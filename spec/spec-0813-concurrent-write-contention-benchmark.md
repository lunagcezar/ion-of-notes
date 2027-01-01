# Spec 0813: Concurrent incremental SQLite write contention benchmark

## Purpose and scope

Add an opt-in contention benchmark to `tests/load.rs` where multiple threads
issue idempotent V2 page PATCH requests against a shared SQLite-backed
WorkspaceServer. It measures lock-wait-inclusive p50/p95/max latency,
throughput, and verifies final persisted page titles and coherent digest after
SQLite reopen. The default gate remains untouched.

## Evidence used

- R31 §10/13 performance recommendation: measure concurrent writes and
  contention after persistence/revision architecture changes.
- Existing load harness and single workspace lock.

## Acceptance criteria

- **Given** `ION_OF_NOTES_CONTENTION_PERF=1`, **then** configurable pages,
  threads and iterations run through real V2 PATCH requests with unique
  idempotency keys and SQLite snapshot storage.
- **Given** concurrent writes to distinct pages, **then** all succeed, final
  persisted titles match each thread's last edit and revision digest is
  coherent after reopen.
- **Given** default gate, **then** test returns immediately without the opt-in
  environment variable.
- **Given** results, **then** total ms, writes/sec, p50/p95/max ms and fixture
  dimensions are printed.

## Test scenarios

- `tests/load.rs::concurrent_sqlite_incremental_writes_report_contention_tail`
- Reduced run: pages=20 threads=4 writes=12, 22.92 ms, 523.7 writes/sec,
  p50 6.172 ms, p95 12.306 ms, max 12.512 ms (debug profile).
- Full release run recorded in spec 0818.

## Plan and task list

1. Add configurable multi-thread V2 PATCH contention benchmark with reopen
   verification.
2. Run reduced debug verification and commit docs.

## Verification

- Green: reduced contention run passes with all thread edits present and
  digest coherent after SQLite reopen.
