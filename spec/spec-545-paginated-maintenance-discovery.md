# Spec 545 - Paginated publication-maintenance workspace discovery

## Purpose and scope

Address R17-04 from the seventeenth deep code review. All-workspace
publication maintenance loaded every distinct workspace identifier from
`cluster_event_publications` into one vector before applying the deletion
budget. Replace this with deterministic keyset-paginated discovery of eligible
workspaces and a resumable progress cursor.

## Acceptance criteria

- Workspace discovery orders by `workspace_id` with a strictly-greater keyset
  cursor and a bounded page size
  (`MAINTENANCE_WORKSPACE_PAGE_SIZE = 128`, plus one lookahead row to report
  `has_more`).
- Discovery selects only workspaces with at least one expired identity that
  is not protected by a pending publication row; workspaces containing only
  fresh or pending identities are not scanned.
- `prune_expired_publications_page(after_workspace, max_workspaces, max_rows)`
  returns `PublicationMaintenanceProgress { deleted_rows,
  scanned_workspaces, next_cursor, has_more }`.
- A workspace whose row budget is exhausted before finishing keeps the cursor
  before it so the next invocation resumes without skipping remaining rows; a
  fully processed workspace advances the cursor.
- Existing `prune_expired_publications_all_with_budget` uses paged discovery
  rather than materializing all workspace ids.
- Regression
  `tests/multi_node_postgres.rs::postgres_publication_maintenance_discovers_eligible_workspaces_in_resumable_pages`
  covers deterministic ordering, one-workspace pages, fresh/pending exclusion,
  partial workspace budget resumption and eventual completion.

## Design

`src/cluster/postgres/mod.rs` adds the progress type, keyset lookup with a
cutoff computed from database time and retention, and the public page method;
`PublicationMaintenanceProgress` is re-exported from `crate::cluster`.

## Verification

Required PostgreSQL multi-node suite with
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

The all-workspace convenience method can still visit multiple pages until its
row budget is spent; independent workspace/batch/time budgets are added by
specs 546-547.
