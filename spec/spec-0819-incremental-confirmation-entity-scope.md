# Spec 0819: Incremental confirmation covers every effectively changed entity

## Purpose and scope

Close R31/R32 finding R32-01. Record the canonical `WorkspaceMutationPlan`
scope of every committed write alongside its collaboration sequence and use
the union of affected page ids for incremental confirmation instead of the
single change-log `page_id`. Descendant trash/restore, parent marker changes,
moves, duplicates and independent concurrent patches must all be present in
the delta.

## Evidence used

- R32 review reproduction where trashing `Home` left `Child` active in the
  reconstructed confirmation and a later full replace reverted the trashed
  descendant.
- Existing `WorkspaceMutationPlan` from spec 0805 and confirmation endpoint
  from spec 0809.

## Acceptance criteria

- **Given** a committed structural mutation, **then** the confirmation delta
  includes every page changed or removed by its mutation plan.
- **Given** a sequence of trash/restore, move, duplicate, marker changes and
  independent PATCH, **then** applying the incremental confirmation to the
  previous snapshot equals the full workspace response.
- **Given** a change without recorded scope metadata, **then** the endpoint
  fails closed with `reset_required = true` so the client fetches a full
  snapshot.

## Test scenarios

- `tests/client.rs::incremental_confirmation_includes_every_page_changed_by_structural_mutations`
- `tests/client.rs::incremental_confirmation_tracks_moves_restores_markers_and_duplicates`
- Existing incremental confirmation client tests.

## Plan and task list

1. Add serialized confirmation scope metadata per collaboration sequence.
2. Compute mutation plans before revision/version mutation in commit and CRDT
   paths and record their page scope.
3. Aggregate scopes in the confirmation endpoint with fail-closed fallback.
4. Verify reconstructed workspace equality and commit.

## Verification

- Red test failed with delta pages `["p-projects", "p-start"]` missing
  trashed descendant `p-tasks`.
- Green targeted client confirmation tests (4 passed): descendant trash,
  restore, move markers, duplicate subtree and independent patch all
  reconstruct equal full workspace with matching digest.
