# Spec 543 - Workspace cleanup uncertainty and deferred recovery

## Purpose and scope

Address R17-03 from the seventeenth deep code review. When post-commit
workspace lease validation fails and the bounded cleanup cannot acquire its
row lock, acquisition reported `TimedOut` with no lease handle while durable
ownership remained active and unobservable beyond a warning/log. Implement the
chosen contract: bounded immediate cleanup, bounded token-specific deferred
recovery queue, observable metrics and lease TTL as the final safeguard.

## Acceptance criteria

- Workspace immediate cleanup failure records `Deferred`/`Uncertain` metrics
  and enqueues a bounded entry containing exact `workspace_id`, `node_id` and
  `token` (deduplicated, max 64 entries).
- `PostgresSharedAdapters::retry_deferred_ownership_cleanups()` performs a
  bounded token-specific cleanup attempt (connection checkout bounded by the
  cleanup pool budget and at most 16 entries), clears entries when resolved
  (`Cleared`/`AlreadySuperseded`/`AlreadyExpired`), records
  `deferred_recovered`/`deferred_pending`, and stops on contention.
- Lease release closure uses the same bounded cleanup and enqueues deferred
  recovery on failure rather than blocking indefinitely.
- Metrics expose failed/deferred/uncertain/deferred_recovered/deferred_pending
  counters; lease expiry remains the bounded final safeguard when recovery is
  never exercised.
- Regression
  `tests/multi_node_postgres.rs::postgres_workspace_cleanup_uncertainty_is_observable_and_recoverable`
  commits workspace ownership, holds its row lock across delayed post-commit
  validation, verifies bounded `TimedOut` return with active durable ownership
  and deferred metrics/queue, then releases the lock and verifies explicit
  recovery clears the exact token and updates counters.

## Design

`ownership.rs` owns the bounded queue helpers; `PostgresSharedAdapters` holds
shared metrics and the deferred queue; `leases.rs` records/enqueues failed
cleanup and exposes recovery through the public adapter method. No unbounded
retry loop is introduced; operators/startup/maintenance can call the recovery
method.

## Verification

Required PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

Deferred recovery is caller/startup-triggered, not a database timer; the
active lease TTL bounds any ownership left behind when deferred recovery is
never invoked.
