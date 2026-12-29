# Spec 546 - Independent maintenance workspace, row, batch and time budgets

## Purpose and scope

Address R17-04 from the seventeenth deep code review. Bounding deleted rows
alone still allowed maintenance to scan unbounded workspaces, run unbounded
batches or spend unbounded wall time. Introduce an explicit maintenance budget
with independent limits and apply transaction-local timeouts so SQL work is
bounded too.

## Acceptance criteria

- `PublicationMaintenanceBudget` carries `max_deleted_rows`,
  `max_workspaces`, `max_batches` and a monotonic `deadline`, with default
  limits (`1000` workspaces, `100` batches, 30 s) and builders
  `with_max_workspaces`, `with_max_batches`, `with_deadline`,
  `with_time_budget`.
- `prune_expired_publications_all_budgeted(&budget)` returns
  `PublicationMaintenanceProgress` while respecting every independent limit;
  `prune_expired_publications_with_limits(workspace, &budget)` enforces row,
  batch and deadline limits for one workspace.
- Maintenance batch transactions apply the remaining deadline as
  transaction-local lock/statement timeouts and stop cleanly on deadline
  timeouts, preserving independently committed earlier batches.
- Existing convenience methods delegate to the new budgets without changing
  their external behavior for ordinary test sizes.
- Regression
  `tests/multi_node_postgres.rs::postgres_publication_maintenance_honors_independent_workspace_batch_and_time_budgets`
  covers workspace-limited progress/cursor, batch-limited progress, completion,
  per-workspace row limit, zero-batch/zero-workspace and elapsed-deadline
  limits.

## Design

`src/cluster/postgres/mod.rs` owns the budget/progress types and batched
maintenance loop; `PublicationMaintenanceBudget` and default constants are
re-exported from `crate::cluster`.

## Verification

Required PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

A row budget stopping inside a workspace leaves the cursor before that
workspace; this is deliberately conservative so no remaining rows are skipped.
