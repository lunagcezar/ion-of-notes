# Spec 0810: Shared conflict-resolution policy for conventional and E2EE editors

## Purpose and scope

Extract the conflict decision policy into `ion-model` (`ConflictResolution`
and `ConflictPolicy`) and route both conventional workspace conflicts and the
encrypted editor through it. `ConflictPolicy::autosave_allowed` is the single
gate used by `commit_edits` and confirmation handling; resolution choices are
KeepLocal, KeepRemote and SaveAsCopy. Conventional resolution supports all
three (SaveAsCopy copies conflicted local pages before keeping remote originals
and resumes saving independent new copies); E2EE supports explicit save as new
encrypted page / reload remote via the same shared choices.

## Evidence used

- R31 §R31-05/§12 recommendation: share the conflict-resolution policy with
  the existing E2EE editor while keeping encrypted content details isolated.
- Spec 0799 conventional conflict suspension/resolution implementation.

## Acceptance criteria

- **Given** non-empty conflicts, **then** shared policy blocks autosave and
  requires an explicit choice; empty conflicts allow autosave.
- **Given** `KeepLocal`/`SaveAsCopy`, **then** policy reports local draft
  preservation; only `KeepLocal` reports in-place remote overwrite.
- **Given** conventional editor resolution, **then** the generalized
  `resolve_workspace_conflicts` dispatches all three choices and existing
  keep-local/keep-remote helpers delegate to it.
- **Given** encrypted editor conflict, **then** `apply_conflict_resolution`
  maps shared choices to save-as-new/reload confirmation without changing
  encrypted storage semantics.

## Test scenarios

- `tests/failure_matrix.rs::shared_conflict_policy_governs_autosave_and_resolution_choices`
- Existing conventional conflict suspension UI test and E2EE conflict UI tests.

## Plan and task list

1. Add shared policy enum/helper in `ion-model`.
2. Route conventional autosave/resolution and E2EE editor resolution through it.
3. Run failure-matrix/UI/E2EE conflict tests and commit docs.

## Verification

- Green: policy regression and existing conflict tests pass; no existing
  conflict behavior regressions.
