# Spec 530 - Independently committed maintenance prune batches with admin budget

## Purpose and scope

Address R16-03 from the sixteenth deep code review. The maintenance sweep
looped over bounded delete batches inside one long transaction, and callers had
no budget control. Each batch must commit independently and support an
explicit administrator/maintenance row budget while protecting pending
publications.

## Acceptance criteria

- `prune_expired_publications_with_budget(workspace_id, max_rows)` deletes at
  most `max_rows` expired identities, committing each batch in its own
  transaction (at most 1,000 rows per batch) with the workspace advisory lock.
- `prune_expired_publications` keeps the existing unlimited-by-default API with
  a documented maintenance budget (`PUBLICATION_PRUNE_MAINTENANCE_BUDGET`).
- `prune_expired_publications_all_with_budget(max_rows)` shares one budget
  across workspaces; `prune_expired_publications_all` uses the default budget.
- Pending publication identities are never deleted.
- Regression
  `tests/multi_node_postgres.rs::postgres_maintenance_prune_commits_independent_batches_and_honors_budget`
  blocks the second batch on a row lock, observes the first batch already
  committed, verifies pending protection, and exercises per-workspace and
  all-workspace budgets.

## Design

`src/cluster/postgres/mod.rs` factors the pending-aware batch delete through
the shared helper and runs each batch transaction around one delete plus
commit. The advisory lock, database clock cutoff and batch accounting are
scoped to that transaction.

## Verification

The PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`, including the existing retention index
and pending-protection regressions.

## Residual limitations

The sweep remains caller-driven (startup/maintenance); there is no built-in
background scheduler timer.
