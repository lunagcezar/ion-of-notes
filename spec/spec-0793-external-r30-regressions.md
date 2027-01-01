# Spec 0793: External PostgreSQL and Restic R30 regression verification

## Purpose and scope

Verify R30 persistence, concurrency, transactional-conformance and recovery
changes against the external adapters and real operational tooling. A
PostgreSQL cluster test fixture that reasoned about unrelated cross-node writes
was updated to carry the new full-page PATCH edit token returned by each
confirmed write. The real Restic repository round trip and the full disposable
PostgreSQL + Redis smoke suite were executed.

## Evidence used

- R30 spec 0779: full-page PATCH now requires the current page edit token.
  The cross-node matrix reused an initial page snapshot across several PATCHes
  on alternating nodes and was rejected as stale on the second write.
- R30 spec 0788: expanded transactional snapshot conformance exercised against
  PostgreSQL in `tests/postgres_store.rs`.
- `scripts/bash/smoke-external.sh`,
  `tests/backup_restic.rs::restic_job_round_trips_with_a_real_repository_when_enabled`.

## Acceptance criteria

- **Given** cross-node unrelated writes separated by membership, share,
  account, comment, workspace replacement and CRDT operations, **then** each
  page PATCH sends the edit token returned by the previous confirmed response
  and persists after restart.
- **Given** disposable PostgreSQL and Redis containers, **then** the external
  smoke script passes all postgres_store, multi_node_postgres and redis_limits
  tests and the external-feature server image reaches `/ready`.
- **Given** a real Restic repository, **then** the backup job, snapshot listing
  and restore drill verification succeed.
- **Given** Docker/TLS/external-network opt-in tests, **then** this spec
  records the exact executed commands and does not claim unrun checks.

## Test scenarios

- `ION_OF_NOTES_RESTIC_SMOKE=1 cargo test --no-default-features --test backup_restic restic_job_round_trips_with_a_real_repository_when_enabled -- --nocapture`
- `bash scripts/bash/smoke-external.sh`
- `tests/multi_node_postgres/persistence.rs::postgres_cross_node_matrix_preserves_state_across_unrelated_writes_and_restart`

## Plan and task list

1. Run the external smoke suite and identify R30 regressions.
2. Update the cross-node fixture to consume returned page edit tokens.
3. Re-run the full external smoke script and the real Restic smoke test.
4. Record the results and commit.

## Verification

- Green Restic real smoke: 1 passed (repository init, backup job, snapshot
  listing, restore drill report with workspace revision 7 and snapshot id).
- Green `scripts/bash/smoke-external.sh`: PostgreSQL/Redis integration tests
  passed (multi_node_postgres 53, postgres_store 3, redis_limits 1);
  external-feature Docker image built and reached `/ready`; final line
  `External PostgreSQL/Redis smoke passed.`
