# Spec 532 - Separate warm, cold, peer-invalidated and recovery clustered workloads

## Purpose and scope

Address R16-04 from the sixteenth deep code review. The clustered request
benchmark grouped reads across warm and cold projection states, and did not
measure explicit peer-invalidated reads or mandatory recovery after a failed
clustered write (spec 527). Separate these workloads so each measurement has
one clear cache/precondition state.

## Acceptance criteria

- The clustered matrix reports distinct workloads for:
  - `warm_read`: repeated reads with a current cached projection;
  - `cold_read`: first read on a fresh node with no cached projection;
  - `peer_invalidated_read`: peer writes, then this warm node reads and reloads
    the changed revision;
  - `recovery`: a failed clustered write followed by the next read performing
    mandatory authoritative recovery;
  - existing sequential/alternating writes and clustered CRDT updates.
- A `BenchmarkStore` test adapter counts projection loads and injects
  one-shot write failures plus load outages for the recovery workload.
- Each workload reports latency percentiles and average allocated bytes;
  projection load counts are printed separately for warm/cold/peer/recovery.

## Design

`tests/postgres_perf.rs` adds a delegating `BenchmarkStore` implementing
workspace/collaboration/snapshot/cluster document ports with projection-load
counters and deterministic failure injection. `clustered_node` accepts the
wrapper; the matrix creates the cold nodes separately and drives the recovery
workload through one failed write with failed loads followed by a successful
recovery read.

## Verification

`ION_OF_NOTES_POSTGRES_PERF=1 ION_OF_NOTES_POSTGRES_TEST_URL=...
ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1
ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=clustered_small cargo test --locked
--no-default-features --features postgres --test postgres_perf
postgres_clustered_request_path_matrix -- --exact --nocapture
--test-threads=1`

## Residual limitations

The diagnostic wrapper adds small counter/delegation overhead, equal across
the compared clustered paths; it is benchmark-only.
