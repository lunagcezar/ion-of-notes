# Spec 490 - Bound all PostgreSQL lease acquisition stages by the caller deadline

## Purpose and scope

Correct R14-06: the workspace lease acquisition loop bounded pool checkout and
advisory-lock attempts, but its `SELECT ... FROM cluster_workspace_leases ...
FOR UPDATE` could block indefinitely on a row lock. The reproduction held the
lease row for ~450 ms with a 100 ms caller timeout and observed `TimedOut`
after ~469 ms. Connection creation also used a separate fixed five-second
timeout, and post-timeout cleanup used an unbounded pool checkout/statement.

## Reproduced failure sequence

- Caller requests `acquire(workspace, node, Duration::from_millis(100))`.
- The advisory lock is available, but an unrelated transaction holds the
  workspace lease row lock for ~450 ms.
- Acquisition enters `SELECT ... FOR UPDATE` and blocks on the row lock.
- After release, the deadline is checked and `TimedOut` is returned, but only
  after 469 ms, over four times the requested timeout.

## Acceptance criteria

- Every blocking stage of acquisition respects one monotonic deadline:
  connection-pool checkout, connection creation, advisory lock acquisition
  (non-blocking try loop), statement/row-lock execution, commit validation,
  and cleanup after a late success.
- For a 100 ms acquisition under a 450 ms lease-row lock hold, acquisition
  returns `TimedOut` near the budget (not after the lock holder releases) and
  leaves no ownership row behind.
- Pool connection factories can receive the remaining budget; PostgreSQL's
  connect and TCP user timeouts use the smaller of the configured timeout and
  that remaining budget.
- Timeout errors from PostgreSQL lock/statement cancellation map to
  `io::ErrorKind::TimedOut`.
- Successful acquisitions after contention still return a usable lease;
  advisory-lock timeout tests and database-clock tests remain green.

## Design and implementation

- `src/store/pool.rs`:
  - Added `Pool::with_deadline_factory` so the factory receives remaining
    checkout budget; `with_validator` wraps the existing zero-argument
    factory.
  - `checkout_before` passes `deadline - now` to the factory and rechecks the
    deadline after creation.
  - Added idle-only `Pool::try_checkout` for bounded cleanup paths.
- `src/store/postgres.rs::PostgresStore::open` now constructs the pool with a
  deadline-aware factory whose `postgres::Config` connect timeout and TCP user
  timeout are `min(configured/default, remaining_caller_budget)` clamped to at
  least 1 ms.
- `src/cluster/postgres.rs`:
  - Acquire starts a transaction and applies `SET LOCAL lock_timeout = <ms>;
    SET LOCAL statement_timeout = <ms>` from the caller's remaining budget
    before the advisory lock attempt and again immediately before the lease-row
    `FOR UPDATE`. It refreshes the local limits before commit.
  - PostgreSQL SQLSTATE `55P03` (lock timeout) and `57014` (statement timeout)
    map to `TimedOut`.
  - Post-commit deadline checks and commit-timeout cleanup use the already
    checked-out connection with `SET LOCAL lock_timeout = 10;
    statement_timeout = 25`, never an unbounded pool checkout or unconstrained
    update.

Alternatives considered:
- *`FOR UPDATE NOWAIT` with a retry loop*: avoids lock waits but bounces on
  row contention instead of using the remaining budget; timeouts are bounded
  but slower under short holds.
- *Sleep-based deadline check after a blocking lock*: reproduces the defect;
  rejected.
- *Changing only the advisory-lock path*: previous review already did that;
  row locks and connection creation remained unbounded.

## Tests (red before implementation, green after)

- `tests/pool.rs::pool_passes_remaining_deadline_to_factory_and_try_checkout_is_nonblocking`
  verifies the factory receives a budget <= the 90 ms caller timeout, and
  `try_checkout` returns immediately when the pool is full instead of waiting.
- `tests/multi_node_postgres.rs::postgres_lease_acquisition_bounds_row_lock_waits_to_deadline`
  holds the workspace lease row lock externally, calls `acquire` with a
  100 ms timeout, asserts `TimedOut` arrives at >=70 ms and <300 ms, asserts the
  ownership row remains empty, releases the lock, then acquires a usable lease
  and commits it.
- Existing `postgres_lease_acquisition_enforces_timeout_and_database_time`
  continues to verify advisory-lock timeout and database time.
- Before the fix the row-lock test returned after the external lock release
  (~450 ms) with `TimedOut`.

## Verification

- `cargo test --locked --no-default-features --test pool` passed (3 tests).
- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_lease_acquisition -- --test-threads=1`
  passed against disposable PostgreSQL 16 (2 tests).

## Remaining limitations

- DNS resolution inside the PostgreSQL client library can still exceed the
  connection timeout on some platforms; production URLs should use resolved
  IPs or an operating-system resolver with bounded timeout.
- Worker claim/renew database operations do not yet take a caller-supplied
  timeout budget; their ownership ordering is covered by spec 489.
- Administrative `load_*`/persistence queries use the pool's default five-second
  checkout timeout rather than a per-request deadline.
