# Spec 547 - Maintenance fairness, restartable progress and startup contention

## Purpose and scope

Complete R17-04 verification and operational behavior. Provide cursor-based
restartable all-workspace maintenance, prove eligible-workspace discovery
under thousands of fresh/protected workspaces and a heavy backlog alongside
small workspaces, and bound startup maintenance under database contention.

## Acceptance criteria

- `prune_expired_publications_all_budgeted_from(after_workspace, budget)`
  starts or resumes deterministic workspace-ordered maintenance; the existing
  `prune_expired_publications_all_budgeted` starts from the beginning.
- Discovery work is bounded by the budget deadline through transaction-local
  statement/lock timeouts and stops cleanly with `has_more=true` on timeout.
- Startup maintenance in `build_server_for_postgres` uses a bounded 1-second
  budget and logs when the sweep cannot finish instead of blocking startup.
- Regression
  `tests/multi_node_postgres.rs::postgres_maintenance_fairness_restartable_progress_and_startup_contention`
  covers 2,000 fresh workspaces not scanned, 1,000 protected pending
  workspaces not pruned/discovered, repeated small-budget progress across a
  backlog plus small workspaces using returned cursors until completion, and
  table-lock contention completing within the deadline then resuming.

## Design

`src/cluster/postgres/mod.rs` adds deadline-bounded discovery transactions and
the resumable cursor entry point; `src/app.rs` uses the budgeted startup sweep.

## Verification

Required PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

Fairness is deterministic lexicographic cursor order with conservative cursor
retention when a workspace consumes the row budget; a caller resuming from the
returned cursor guarantees eventual progress without skipping work.
