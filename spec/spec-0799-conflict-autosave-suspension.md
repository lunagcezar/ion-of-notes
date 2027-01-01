# Spec 0799: Suspend autosave during conflicts and require explicit resolution

## Purpose and scope

Close R31-05. The desktop now exposes an `EditorSaveState` lifecycle and
suspends `commit_edits` whenever `ConfirmationController` reports unresolved
conflicts. The local draft and confirmed remote base remain intact until the
user explicitly chooses `resolve_workspace_conflicts_keep_local` (then autosave
may submit the draft against the confirmed edit token) or
`resolve_workspace_conflicts_keep_remote` (replace conflicted resources with the
confirmed remote values while preserving independent local changes).

## Evidence used

- R31-05: the conflict controller recorded conflicts but installed the local
  draft as the active workspace while `commit_edits` still planned and sent a
  full-page PATCH, overwriting the confirmed remote field without an explicit
  decision.
- `src/ui/apply.rs::commit_edits`, `src/ui/apply/workspace.rs`,
  `crates/ion-model/src/diff.rs`.

## Acceptance criteria

- **Given** a conflict is recorded, **then** `editor_save_state` reports
  `Conflicted` and `commit_edits` performs no local or remote autosave while
  preserving the local draft and recorded conflicts.
- **Given** the user chooses keep-local, **then** conflicts clear and the next
  autosave is explicitly allowed against the confirmed page token.
- **Given** the user chooses keep-remote, **then** conflicted workspace/page/
  collection resources take the confirmed values, independent local changes
  remain, conflicts clear and autosave is no longer blocked by conflict state.
- **Given** no conflicts, **then** existing save-state reporting distinguishes
  clean, dirty, saving, confirmation-pending and recovery-required states.

## Test scenarios

- `tests/ui.rs`:
  `workspace_conflicts_suspend_autosave_until_explicit_resolution`
- Existing confirmation controller, duplicate/save and conflict comparison
  tests.

## Plan and task list

1. Add conflict suspension to `commit_edits`, `EditorSaveState`, conflict
   resolution methods and explicit clear operation.
2. Add headless UI regression covering conflicted suspension and both explicit
   resolutions.
3. Run UI/failure-matrix tests and commit docs.

## Verification

- Green: conflict state stays `Conflicted` across frames with autosave
  suspended; keep-local preserves the local draft; keep-remote restores the
  confirmed title; both clear conflicts and resume normal state.
