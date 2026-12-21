# Spec 488 - Evaluate workspace lease expiry after row-lock waits

## Purpose and scope

Correct R14-04: PostgreSQL workspace lease acquisition called `clock_timestamp()`
before locking the existing `cluster_workspace_leases` row, then calculated
`expires_at_ms = earlier_time + ttl`. If the `SELECT ... FOR UPDATE` waited on
another transaction longer than the TTL, acquisition returned a successful
lease that was already expired and unusable.

## Reproduced failure sequence

1. A lease row exists for workspace `W`; an external transaction holds its row
   lock for ~550 ms.
2. The caller uses TTL 300 ms and a 2-second acquisition timeout.
3. Acquisition reads database time before waiting, then blocks on `FOR UPDATE`.
4. After the lock releases, acquisition writes expiry based on the stale
   timestamp and returns success. Reading `expires_at_ms - clock_timestamp()`
   shows roughly -270 ms remaining and a fenced commit is rejected.

## Acceptance criteria

- The authoritative database timestamp used to calculate lease expiry is read
  only after the lease row lock has been acquired.
- Under row-lock contention longer than the TTL but within the caller timeout,
  a successful acquisition returns a lease with positive remaining lifetime and
  a fenced commit using that lease succeeds.
- Inserting a new lease row (no existing row), takeover of expired/empty rows,
  and database-clock expiry semantics are unchanged.
- Caller acquisition deadlines remain enforced (covered in detail by spec 490).

## Design and implementation

In `src/cluster/postgres.rs::RevisionCoordinator::acquire`, the
`db_now_ms(&mut transaction)` call moved from before `SELECT ... FOR UPDATE` to
immediately after that query returns (including when no row exists). Every
expiry calculation and active-owner decision in the loop now uses this fresh
post-lock timestamp. The commit-token path already read database time after
locking the lease row and was not changed.

Alternative considered: use `clock_timestamp()` directly inside the
`UPDATE ... SET expires_at_ms = ...` SQL. That would also be fresh at statement
execution but would not give the Rust loop a consistent timestamp for the
owner-expiry branch; evaluating once after the lock is clearer and also lets
tests observe the chosen time.

## Tests (red before implementation, green after)

`tests/multi_node_postgres.rs::postgres_lease_expiry_is_evaluated_after_row_lock_wait`:

- Creates a lease row, holds it with an external `FOR UPDATE` transaction,
  starts acquisition on another thread with a 300 ms TTL and 2 s timeout, holds
  the lock for 550 ms, releases it, and asserts acquisition succeeds.
- Queries PostgreSQL `clock_timestamp()` and `expires_at_ms`, asserting
  `expires > db_now` and that expiry is within ~400 ms of the fresh clock.
- Calls `commit_lease` on the returned lease and asserts success, proving the
  token is usable.
- Before the fix the stale timestamp produced `expires <= db_now` and the
  commit check rejected the lease.

## Verification

- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_lease_expiry_is_evaluated_after_row_lock_wait -- --test-threads=1`
  passed against disposable PostgreSQL 16.

## Remaining limitations

- Expiry is based on the post-lock database timestamp at acquisition commit;
  an extremely short TTL can still expire during downstream work, which the
  accepting transaction fence (spec 475) rejects as intended.
- Full row-lock/statement deadline bounding for acquisition is addressed by
  spec 490.
