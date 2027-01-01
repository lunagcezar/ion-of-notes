# Spec 0825: Persistent conflict state across confirmations

## Purpose and scope

Close R32-04. Treat confirmation conflicts as persistent edit state with
Clean -> Dirty -> Conflicted -> Resolved lifecycle. Repeated or subsequent
confirmations update the remote snapshot/version but must not clear an
unresolved conflict; only explicit resolution clears it. Preserve conflict
base, local, remote and remote revision context for diagnostics and UI.

## Evidence used

- R32 reproduction: applying the same confirmation a second time removed the
  conflict because the draft then looked like an ordinary local edit.
- Shared controller from specs 0785/0810.

## Acceptance criteria

- **Given** a conflict is recorded, **then** reapplying a confirmation keeps
  the conflict and `EditorSaveState::Conflicted`.
- **Given** new confirmations while unresolved, **then** base/local/remote
  context and remote revision update while conflict identities accumulate
  without duplicates.
- **Given** explicit `clear_conflicts`, **then** a later confirmation can be
  clean again.

## Test scenarios

- `tests/ui.rs::repeated_workspace_confirmation_keeps_unresolved_conflict`
- `tests/failure_matrix.rs::shared_confirmation_controller_tracks_conflicts_and_clears_on_merge`

## Plan and task list

1. Add `ConfirmationConflictContext` and persistent state to
   `ConfirmationController`.
2. Preserve conflicts on merged or repeated confirmations; clear only through
   explicit resolution.
3. Update controller regression and verify red/green UI behavior.

## Verification

- Red UI test failed with `Dirty` instead of `Conflicted` after second
  confirmation.
- Green: repeated confirmation keeps conflict, draft and context; explicit
  clear enables clean confirmation.
