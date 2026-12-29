# Spec 505 - Usable workspace lease lifetime after delayed ownership writes

## Purpose and scope

Fix R15-01 from the fifteenth deep code review. Spec 488 moved the
authoritative database time read after the lease-row lock, but the ownership
write itself can still block (for example on a conflicting table lock).
Expiration calculated before that wait can return an already-expired lease.

## Acceptance criteria

- Given a blocked INSERT or UPDATE of `cluster_workspace_leases` that waits
  longer than the lease lifetime within the caller deadline, `acquire` returns
  a lease whose database expiration is in the future and immediately usable
  for an actual fenced workspace mutation and `commit_lease`.
- Ownership expiration is calculated inside the SQL write statement at
  execution time, not from a timestamp read before the write.
- After commit, acquisition verifies authoritative database time is still
  before the returned expiration; otherwise it cleans up its token and retries
  while budget remains (or returns `TimedOut`).
- A table lock delaying ownership insertion past the caller deadline returns
  `TimedOut` within budget and leaves no ownership row.
- Reacquisition by the same node after release returns a distinct token.
- A blocked ownership update on an existing expired/released row also returns
  a usable renewable lease.

## Tests

- `tests/multi_node_postgres.rs::postgres_workspace_lease_survives_delayed_ownership_writes_and_deadline`
  - delayed INSERT and delayed UPDATE past the 300 ms lifetime;
  - actual `persist_cluster_documents_fenced_scoped` mutation and
    `commit_lease` with the returned lease;
  - same-node token distinctness after release;
  - blocked write past a 150 ms acquisition deadline returns `TimedOut` and
    leaves no row.
- Existing lease deadline, post-row-lock expiry and same-lease conflict tests
  remain green.

## Implementation

- `src/cluster/postgres/leases.rs` calculates expiry with PostgreSQL
  `clock_timestamp()` inside `INSERT`/`UPDATE ... RETURNING expires_at_ms`.
- After commit the adapter reads authoritative time again; expired results are
  cleaned up by token and retried only while the original deadline remains.
- Red baseline: new test failed with `expires 1798384098615, db now
  1798384098904`; green after the change.

## Verification

`ION_OF_NOTES_POSTGRES_TEST_URL=... cargo test --locked --no-default-features
--features postgres --test multi_node_postgres
postgres_workspace_lease_survives_delayed_ownership_writes_and_deadline --
--exact --nocapture --test-threads=1` passed.

## Residual limitations

- The caller deadline is still applied to lock/statement waits; commit and
  post-commit validation use bounded local checks. A dedicated shared
  ownership-window abstraction is tracked by spec 516.
- Physical Android verification remains out of scope.
