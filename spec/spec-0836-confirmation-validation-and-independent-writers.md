# Spec 0836: Confirmation validation and independent writer benchmark

## Purpose and scope

Close R32 benchmark recommendations. Strengthen the release remote-save
benchmark to validate exact reconstructed workspace equality/digest after every
save, exercise simultaneous sibling edits and multiple structural mutations
between confirmations, measure serialization/PATCH/confirmation/reconstruction
separately with p50/p95/p99 and fallback rate. Add an opt-in SQLite benchmark
using independent server/store connections per writer thread.

## Evidence used

- R32 recommendations in §7.3 and contention methodology caveat.
- Existing release remote-edit benchmark (0812) and shared-mutex contention
  harness (0813).

## Acceptance criteria

- **Given** the release remote-save benchmark, **then** each reconstructed
  confirmation equals the full workspace and matching digest; simultaneous
  sibling edits and structural batch changes are present; fallback rate is
  reported.
- **Given** independent writer benchmark, **then** each thread uses its own
  server and SQLite connection, metrics report throughput/p50/p95/max and
  reopened SQLite keeps every thread's durable title.

## Test scenarios

- Reduced release run: `ION_OF_NOTES_RELEASE_PERF=1 ION_OF_NOTES_RELEASE_PERF_REMOTE_PAGES=200 ION_OF_NOTES_RELEASE_PERF_REMOTE_MUTATIONS=3 cargo test --release --features desktop --test release_perf release_remote_incremental_save_with_idempotency_benchmark -- --nocapture`
- Reduced independent run: `ION_OF_NOTES_INDEPENDENT_WRITER_PERF=1 ION_OF_NOTES_INDEPENDENT_WRITER_PAGES=20 ION_OF_NOTES_INDEPENDENT_WRITER_THREADS=4 ION_OF_NOTES_INDEPENDENT_WRITER_ITERATIONS=3 cargo test --no-default-features --test load independent_sqlite_servers_report_writer_contention -- --nocapture`
- Full release harness optional.

## Plan and task list

1. Extend release benchmark with deep trees, sibling edits, structural batch,
   phase timing, p99, fallback rate and full validation.
2. Add independent SQLite writer contention benchmark with reopen checks.
3. Run reduced release and debug harnesses, record methodology/results, commit.

## Verification

- Release reduced run passed: 201 pages, confirmation 7,815 B vs workspace
  207,592 B, fallback_rate 0.000, serialize 0.005 ms, patch 0.732/0.732 ms,
  confirmation 0.445/0.445 ms, reconstruct 0.509/0.509 ms, full validation
  2.401 ms, total p50/p95/p99 1.182 ms; all full-equality/digest assertions
  passed.
- Independent writer run passed: 20 pages, 4 threads, 12 writes, 23.22 ms,
  516.7 writes/s, p50 1.863 ms, p95 8.000 ms, max 11.467 ms; all titles
  persisted after SQLite reopen.
