# Spec 542 - Shared bounded ownership cleanup contract

## Purpose and scope

Address R17-02 from the seventeenth deep code review. Worker cleanup ran an
ordinary unbounded UPDATE after post-commit validation failure and could wait
indefinitely on a row lock; workspace cleanup had timeouts but ignored and did
not expose cleanup outcomes. Define one bounded compensation policy and
observable outcome/metrics for workspace and worker ownership.

## Acceptance criteria

- `CleanupOutcome` classifies `Cleared`, `AlreadySuperseded`,
  `AlreadyExpired`, `Deferred`, `Uncertain`; `OwnershipCleanupMetrics` exposes
  cleared/superseded/expired/failed/deferred/uncertain counters through
  `PostgresSharedAdapters::ownership_cleanup_metrics()`.
- Shared PostgreSQL cleanup contract: compensation uses a separate bounded
  budget of at most 50 ms connection checkout, 10 ms lock wait and 25 ms
  statement execution; it never changes the primary timeout/error returned to
  the caller; failures are logged and counted.
- Worker delayed claim/renewal cleanup and explicit release use the shared
  bounded helper; workspace acquire cleanup and lease release use the same
  helper; pool checkout for release is bounded by the 50 ms cleanup budget.
- Regression
  `tests/multi_node_postgres.rs::postgres_worker_cleanup_is_bounded_under_row_contention`
  holds an independent row lock during delayed renewal validation and proves
  the operation completes within a bounded time, reports deferred cleanup
  metrics, leaves the row unchanged while locked, and counts a later successful
  exact cleanup.

## Design

`src/cluster/postgres/ownership.rs` owns the cleanup constants, outcome,
metrics counters and bounded transaction helper plus workspace/worker cleanup
statements. `workers.rs` and `leases.rs` call it and record/log outcomes;
`PostgresSharedAdapters` holds the shared counters; public types/constants are
re-exported through `crate::cluster`.

## Verification

PostgreSQL multi-node suite with `ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

A deferred cleanup currently remains visible only through metrics/logs and
natural lease expiry; durable deferred recovery and workspace uncertainty
handling are implemented by spec 543.
