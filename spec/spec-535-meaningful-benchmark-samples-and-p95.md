# Spec 535 - Meaningful clustered benchmark samples and nearest-rank p95

## Purpose and scope

Address R16-04 from the sixteenth deep code review. The clustered matrix used
10/12/10/6 samples and its percentile helper returned the maximum for p95 on
those small populations. Standardize sample populations and percentile
semantics so p95 is reproducible and meaningful.

## Acceptance criteria

- Every clustered workload uses at least 20 measured samples: sequential writes
  20, alternating pairs 20 (40 write samples), warm reads 20, cold reads 20,
  peer-invalidated reads 20, recovery reads 20, incremental CRDT updates 20 and
  full-state CRDT updates 20.
- `percentile` implements nearest-rank semantics (`ceil(percent/100 * n)`,
  1-based), so p95 over 20 samples is the second-highest observation rather than
  the maximum.
- `assert_meaningful_samples` fails the benchmark if any printed p95 has fewer
  than `CLUSTERED_P95_MIN_SAMPLES = 20` samples.
- Output includes per-workload sample counts and `samples=nearest_rank`.
- Regression `tests/postgres_perf.rs::clustered_percentile_uses_nearest_rank`
  checks p50/p95/p100 values for 20 samples and small populations.

## Design

`tests/postgres_perf.rs` replaces hard-coded loop counts with named sample
constants, updates both CRDT and expected-text loops to use the CRDT sample
constants, and expands the printed record with sample populations.

## Verification

`cargo test --locked --no-default-features --features postgres --test postgres_perf clustered_percentile_uses_nearest_rank`
and the clustered matrix with `ION_OF_NOTES_POSTGRES_PERF=1` on
`clustered_small` (debug Windows/PostgreSQL 16, 2026-12-27: 20 samples each,
warm_read_p50 16.62 ms/p95 23.22 ms, sequential p50 55.53 ms/p95 59.04 ms,
crdt_incremental payload 28 B vs full-state 7,880 B).

## Residual limitations

Debug-profile measurements remain diagnostic; release-host reruns use the same
harness and now have enough samples for nearest-rank p95 comparison.
