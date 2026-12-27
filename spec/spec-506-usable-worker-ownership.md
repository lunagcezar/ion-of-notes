# Spec 506 - Usable worker ownership after delayed claim or renewal writes

## Purpose and scope

Fix R15-02 from the fifteenth deep code review. Spec 489 moved time reading
after the worker ownership row lock, but a blocked ownership INSERT/UPDATE can
still outlive the lease lifetime after that read.

## Acceptance criteria

- A claim delayed during ownership INSERT or takeover UPDATE past the requested
  lifetime returns ownership whose expiration is still in the future and which
  is visible as active through `owner`.
- A renewal validation that succeeds before a blocked UPDATE cannot revive
  ownership that expired during the UPDATE wait; the renewal returns `None`.
- Another node can then claim the expired job with a newer generation; the old
  worker cannot renew.
- Claim and renewal expiration are calculated at SQL execution time with
  PostgreSQL `clock_timestamp()` and returned via `RETURNING expires_at_ms`.
- Renewal UPDATE requires surviving ownership at execution time; post-commit
  checks reject expired results (claim ownership is cleared preserving the
  generation).

## Tests

- `tests/multi_node_postgres.rs::postgres_worker_claim_and_renew_survive_or_reject_delayed_ownership_writes`
  - delayed INSERT claim past 300 ms TTL;
  - delayed takeover UPDATE past TTL;
  - delayed renewal UPDATE past original ownership expiry;
  - expired-job takeover and stale renewal rejection.
- Existing worker row-lock, renewal and generation tests remain green.

## Implementation

- `src/cluster/postgres/workers.rs`:
  - INSERT/UPDATE claim statements add TTL to execution-time
    `clock_timestamp()` and return `expires_at_ms`;
  - `renew` UPDATE re-checks `expires_at_ms` against execution-time clock and
    computes the new deadline there;
  - post-commit authoritative time validation clears an expired new claim or
    returns `None` for expired renewal.
- Red baseline: test failed with `delayed claim returned expired ownership:
  1798384230252 <= 1798384230449`; green after the change.

## Verification

`ION_OF_NOTES_POSTGRES_TEST_URL=... cargo test --locked --no-default-features
--features postgres --test multi_node_postgres
postgres_worker_claim_and_renew_survive_or_reject_delayed_ownership_writes --
--exact --nocapture --test-threads=1` passed.

## Residual limitations

- Worker claim/renew have no caller-supplied deadline parameter; bounded
  worker acquisition deadlines and a shared ownership-window contract are
  tracked by spec 516.
- External webhook/email idempotency after an ownership loss remains covered by
  existing delivery/retry tests and the process-level rehearsal in spec 518.
