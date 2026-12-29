# Spec 501 - Rolling replacement with an actively blocked old-schema write

## Purpose and scope

Complete roadmap proposal 494 ("failure-oriented rehearsal"): the rolling
migration rehearsal already verified retained legacy publication recovery and a
post-migration previous-schema publication. This spec adds an actively blocked
old-schema write during node replacement and verifies the uncommitted
transaction rolls back while the replacement node preserves the last confirmed
state.

## Acceptance criteria

- During stage 2, before replacing old node A, a disposable PostgreSQL
  connection holds a row lock on `workspace_meta` (`SELECT ... FOR UPDATE`) in a
  transaction.
- A real authenticated PATCH request to old node A for a distinctive title is
  sent concurrently and is observed waiting on a lock (`pg_stat_activity`,
  `wait_event_type = 'Lock'`) before replacement.
- Node A is stopped and recreated with the current-schema image while that
  write is blocked; stale lease ownership is expired in the row (simulated
  expiry of the killed node's lease), jobs are drained/removed and the new node
  becomes ready on the current schema.
- The distinctive blocked title never commits; both nodes read the previous
  confirmed title.
- Scenario `blocked-write-during-replacement` is recorded in the rehearsal
  summary, jobs are cleaned up in `finally`, and deployment tests guard the
  scenario in the script.

## Implementation

`scripts/powershell/smoke-rolling-migration.ps1` gains the blocked-write stage using
PowerShell background jobs:
- `lockJob`: `docker exec psql -c "BEGIN; SELECT ... FOR UPDATE; SELECT pg_sleep(5); COMMIT;"`.
- `writeJob`: `Invoke-WebRequest PATCH /api/pages/{id}` against old node A.
- Wait loops poll `pg_stat_activity` for the sleeping blocker and then for a
  blocked query matching `workspace_meta`.
- `Replace-Node` swaps node A to the current image, clears stale lease
  ownership, drains jobs, waits for `/ready`, asserts schema version and
  confirmed page title, and emits the scenario note.
- `finally` stops/removes any leftover jobs before container cleanup.

`tests/deployment.rs` requires the `blocked-write-during-replacement` scenario
string.

## Verification

- `cargo test --locked --no-default-features --test deployment rolling_migration_rehearsal_script_covers_mixed_versions`
  passed.
- `pwsh -NoProfile -File scripts/powershell/smoke-rolling-migration.ps1 -TimeoutSec 180`
  passed on clean commit `959b471` on 2026-12-22 with PostgreSQL 16.16 and Redis
  7.4.12 (`working_tree_dirty=false`, schema 6→11): retained legacy publication
  recovered at sequence 4, late previous-schema publication at sequence 5,
  `blocked-write-during-replacement` rolled back the blocked old write and
  preserved the confirmed title, mixed media/CRDT scenarios passed, and old v6
  image rejected schema 11. Artifact: `target/rolling-migration/summary.json`
  plus node/guard logs (ignored build output).

Commit: `959b471`.

## Remaining limitations

- The blocker uses a row lock plus a timed SQL sleep and kills the old node
  process; this models an interrupted blocked write rather than an OS-level
  network partition.
- Stale lease ownership after killing a node is simulated as expired in the
  ownership row so the rehearsal remains fast; production recovery waits for
  lease TTL expiry.
