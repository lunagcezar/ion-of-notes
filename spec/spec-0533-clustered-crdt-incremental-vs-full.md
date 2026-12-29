# Spec 533 - Separate incremental and full-state clustered CRDT workloads

## Purpose and scope

Address R16-04 from the sixteenth deep code review. The clustered CRDT
benchmark encoded every update with `encode_diff_v1(&StateVector::default())`,
which is a complete document state update, and mislabeled it as the normal
CRDT edit path. Separate realistic incremental edit updates from full-state
updates and report payload sizes with both latencies.

## Acceptance criteria

- `crdt_incremental` measures updates encoded against the client's previous
  state vector (only the newly inserted text), applied through
  `cluster_apply_crdt_update`.
- `crdt_full_state` separately measures complete documents encoded against an
  empty default state vector with the same applied update path.
- Both workloads print p50/p95 latency, average allocated bytes and average
  encoded update bytes.
- The matrix asserts incremental average update bytes are smaller than
  full-state average update bytes.
- Correctness of applied updates remains checked by the exact final text
  assertion added in spec 534.

## Design

`tests/postgres_perf.rs` captures `client_doc.transact().state_vector()` before
each incremental insert and encodes the diff against it; the full-state loop
explicitly retains `StateVector::default()` under its own workload label.

## Verification

`ION_OF_NOTES_POSTGRES_PERF=1 ION_OF_NOTES_POSTGRES_TEST_URL=...
ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=clustered_small cargo test --locked
--no-default-features --features postgres --test postgres_perf
postgres_clustered_request_path_matrix -- --exact --nocapture
--test-threads=1`

## Residual limitations

The benchmark still uses the same single page/block fixture for both CRDT
workloads; the full-state update intentionally reflects accumulated history.
