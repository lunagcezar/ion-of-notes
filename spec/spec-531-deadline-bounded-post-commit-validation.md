# Spec 531 - Deadline-bounded post-commit ownership validation

## Purpose and scope

Address R16-05 from the sixteenth deep code review. Workspace lease
acquisition read `db_now_ms` after commit outside any transaction timeout and
without a final elapsed-deadline check; worker claim/renew had the same
unbounded post-commit clock read. A slow validation response could return
ownership after the caller deadline or after the lease expired.

## Acceptance criteria

- Post-commit authoritative time reads run in a transaction with the caller's
  remaining budget applied as transaction-local `lock_timeout` and
  `statement_timeout`; deadline is rechecked before and after the read/commit.
- Any post-commit validation error, timeout or final deadline overrun cleans
  up the acquired/renewed ownership row (owner/token cleared, expiry zeroed)
  and returns `TimedOut`/error instead of a lease.
- Expired post-commit validation cleans ownership and retries (workspace
  lease) or returns `None` (worker ownership).
- `WorkerCoordinator::claim_with_timeout` / `renew_with_timeout` expose
  explicit operation deadlines while existing `claim`/`renew` keep a bounded
  default.
- Regression
  `tests/multi_node_postgres.rs::postgres_post_commit_ownership_validation_is_deadline_bounded_and_cleans_up`
  deterministically delays post-commit validation for workspace acquire,
  workspace expiry retry, worker claim, worker renewal and expired worker
  claim, checking elapsed time and durable cleanup rows.

## Design

`src/cluster/postgres/database_time.rs` adds shared deadline error mapping,
transaction-local timeout setup and `db_now_ms_bounded` (delay + bounded
transaction + repeated elapsed checks). Workspace leases and worker ownership
call it after commit and clean up ownership on failures. Both workspace and
worker transactions apply the same deadline-local timeouts.

## Verification

The PostgreSQL multi-node suite with `ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`,
including delayed ownership and deadline regressions.

## Residual limitations

The diagnostic post-commit delay builder is a test hook; normal operation uses
zero delay. DNS resolution inside the PostgreSQL client remains outside the
statement timeout on some platforms.
