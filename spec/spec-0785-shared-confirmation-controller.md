# Spec 0785: Shared confirmation, reconciliation and conflict controller

## Purpose and scope

Close R30-11's controller finding. Confirmation reconciliation now runs through
one shared `ConfirmationController` in the model crate. It wraps the three-way
merge, reports explicit `WorkspaceConflict` entries, retains the local draft on
conflict, records the latest conflicts for diagnostics, and clears them after a
later clean merge. Desktop local and remote confirmation paths all call one app
helper backed by this controller instead of repeating reconciliation snippets.

## Evidence used

- R30 review: confirmation reconciliation and conflict handling were duplicated
  across local duplicate, remote save, remote snapshot retry and duplicate
  result paths, while benchmarks compared simplified values instead of using a
  real conflict controller.
- `crates/ion-model/src/diff.rs`, `src/ui/apply/workspace.rs`,
  `src/ui/apply/remote.rs`, `src/ui/app.rs`.

## Acceptance criteria

- **Given** independent local and confirmed changes, **when** the controller
  confirms, **then** it returns the merged workspace, no conflicts, and clears
  previously recorded conflicts.
- **Given** divergent same-field changes, **then** it returns the local draft
  with explicit conflict resource/field entries, records them in
  `conflicts()`, and reports `has_conflicts()`.
- **Given** desktop local or remote confirmation, **then** the application
  applies the controller outcome to active and baseline workspaces and
  invalidates comment/sidebar caches in one place.
- **Given** the legacy convenience function, **then** it delegates to the same
  controller rather than maintaining a second merge path.

## Test scenarios

- `tests/failure_matrix.rs`:
  `shared_confirmation_controller_tracks_conflicts_and_clears_on_merge`
- Existing `three_way_confirmation_merges_independent_same_page_changes`,
  duplicate and remote confirmation tests.

## Plan and task list

1. Add the red controller regression and observe the missing shared type.
2. Add `ConfirmationOutcome`/`ConfirmationController`, delegate the convenience
   function, store the controller in the app and route local/remote
   confirmations through one helper.
3. Run failure-matrix, UI and remote confirmation suites and commit docs.

## Verification

- Green: controller regression passes; conflict tracking retains local draft
  and clears on clean merge; all confirmation call sites use the shared helper.
