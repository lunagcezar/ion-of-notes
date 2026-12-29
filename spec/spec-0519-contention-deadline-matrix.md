# Spec 519 - Controlled contention and delayed-write regression matrix

## Purpose and scope

Consolidate the fifteenth-review contention coverage (R15-01/02) across
workspace and worker ownership, including deadlines leaving existing
released/active rows intact, alongside the delayed insert/update/renewal tests.

## Acceptance criteria

- Regression seeds a released ownership row and an active lease with a longer
  TTL, holds a conflicting table lock on `cluster_workspace_leases`, and makes
  two acquisitions miss a short caller deadline.
- Timed-out acquisitions return `TimedOut` within budget; the released row
  stays released (`owner=''`, `expires_at_ms=0`), the active row keeps its
  owner and fencing token, and the active lease still commits successfully.
- Existing matrix coverage remains:
  - workspace delayed INSERT/UPDATE + immediate mutation/commit (spec 505);
  - acquisition deadline during blocked ownership write (spec 505);
  - worker delayed claim/takeover/renewal rejection/takeover (spec 506);
  - retention batched prune with pending protection (spec 512);
  - subscription sequence lookup failure (spec 515).

## Tests

`tests/multi_node_postgres.rs::postgres_contention_deadline_preserves_existing_ownership_rows`
plus the existing delayed ownership and retention tests.

## Implementation

- Test-only regression using `tests/common/postgres_interleaving::DatabaseRowLock`
  and `pg_stat_activity`/table SHARE locks.

## Verification

Targeted regression passed; full PostgreSQL integration suite is rerun in the
final gate.

## Residual limitations

- Controlled table/row-lock interleavings model database contention; network
  partitions/TCP stalls are outside this matrix. Physical Android checks
  remain out of scope.
