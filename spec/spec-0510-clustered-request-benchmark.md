# Spec 510 - Complete clustered request-path benchmark matrix

## Purpose and scope

Address the benchmark need of R15-06 from the fifteenth deep code review.
Existing PostgreSQL benchmarks measured the storage adapter in isolation; the
ordinary clustered HTTP request path also acquires a lease, reloads the full
combined snapshot, catches up events and mirrors the revision.

## Acceptance criteria

- Opt-in `tests/postgres_perf.rs` benchmark
  `postgres_clustered_request_path_matrix` measures complete
  `WorkspaceServer::handle` requests against real PostgreSQL coordination
  adapters for small (10p/100b), typical (100p/5,000b) and large
  (1,000p/50,000b) scenarios (filterable by `ION_OF_NOTES_POSTGRES_PERF_SCENARIOS`
  labels `clustered_small`, `clustered_typical`, `clustered_large`).
- Scenarios report p50/p95 and average allocator bytes for:
  - consecutive page PATCH edits on one node;
  - alternating edits between two nodes;
  - authenticated page GET reads;
  - clustered CRDT updates through `cluster_crdt_sync` /
    `cluster_apply_crdt_update`.
- Fixture validation uses the same exact page/block counts as other matrix
  scenarios and opens schema before truncation.
- Baseline measurements are recorded before projection reuse (spec 511).

## Baseline evidence

Debug-profile Windows/PostgreSQL 16, 2026-12-27:

| Scenario | Operation | p50 | p95 | Avg alloc |
| --- | --- | ---: | ---: | ---: |
| clustered_small (10p/100b) | sequential PATCH | 55.43 ms | 60.07 ms | 938,807 B |
| clustered_small | alternating A/B PATCH | 82.33 ms | 159.97 ms | 2,871,423 B |
| clustered_small | GET page | 22.57 ms | 53.25 ms | 1,301,785 B |
| clustered_small | CRDT update | 86.70 ms | 128.04 ms | 1,604,081 B |
| clustered_typical (100p/5,000b) | sequential PATCH | 357.04 ms | 586.43 ms | 30,244,355 B |
| clustered_typical | alternating A/B PATCH | 614.81 ms | 2,955.00 ms | 85,383,747 B |
| clustered_typical | GET page | 339.40 ms | 429.08 ms | 35,106,345 B |
| clustered_typical | CRDT update | 418.08 ms | 558.32 ms | 34,460,310 B |

At typical size, every clustered request currently transfers/reconstructs the
full combined snapshot (~30-35 MB allocation per request) even for repeated
edits on one node or reads.

## Implementation

- `tests/postgres_perf.rs` adds the clustered server builder helper, request
  percentile/alloc measurement and the opt-in matrix test. No production code
  changes in this spec.

## Verification

`ION_OF_NOTES_POSTGRES_PERF=1 ION_OF_NOTES_POSTGRES_TEST_URL=...
ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1
ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=clustered_small,clustered_typical cargo
test --locked --no-default-features --features postgres --test postgres_perf
postgres_clustered_request_path_matrix -- --exact --nocapture
--test-threads=1` passed and produced the table above.

## Residual limitations

- This spec records baseline latency and allocation; projection reuse is
  implemented and measured by spec 511.
- Physical Android and visual matrix verification remain out of scope.
