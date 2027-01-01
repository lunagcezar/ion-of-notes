# Spec 0783: Restore recomposes subpage relationship markers idempotently

## Purpose and scope

Close R30-09. Restoring a trashed page subtree clears the trashed flags and
re-adds the parent `ChildPage` markers for direct restored child relationships
that were removed by trash. The recomposition checks existing markers first,
so repeated restores or already-present markers never duplicate entries.

## Evidence used

- R30-09: `Workspace::trash_page` removes every `ChildPage` marker pointing at
  a trashed page, but `Workspace::restore_page` only cleared `trashed` and did
  not restore the marker blocks, leaving restored subpages detached in the
  parent document.
- `crates/ion-model/src/workspace.rs`.

## Acceptance criteria

- **Given** a parent page with a child subpage marker, **when** the child
  subtree is trashed and restored, **then** the parent again has exactly one
  `ChildPage` marker for the child.
- **Given** nested descendants in the restored subtree, **then** each parent
  inside the subtree again has exactly one marker for each direct child.
- **Given** restore is called repeatedly or the marker already exists,
  **then** no duplicate marker is created.
- **Given** a restored page whose parent is missing, **then** restore leaves
  flags cleared without panicking or creating an orphan marker.

## Test scenarios

- `tests/model.rs`:
  `restoring_a_subtree_recomposes_child_page_markers_idempotently`
- Existing `trashing_a_page_marks_its_descendants_and_cleans_subpage_lists`
  and subpage normalization tests.

## Plan and task list

1. Add the red restore-marker regression.
2. Recompose missing parent markers for each restored page with a parent and
   mark affected parent search entries dirty.
3. Run model/client tests and commit docs.

## Verification

- Red observed: after restore the parent had zero markers for the child.
- Green: parent and nested child each have exactly one marker after double
  restore; existing trash/normalization tests stay green.
