# Spec 0765: Centralized desktop confirmation and revision propagation

## Purpose and scope

Close R29-06 and R29-07. Confirmed revisions/digests now flow through shared
desktop helpers: local incremental page writes and comment/upload/page-create
mutations update both active and committed baselines; remote replace responses
advance the active workspace revision/digest while preserving edits made during
the request; remote SavePage confirmations reconcile authoritative content.
Local duplicate uses the incremental server command instead of a full snapshot.

## Evidence used

- R29-06: remote `ReplaceWorkspace` updated only `last_committed`, so the second
  structural save sent revision 0 and failed stale validation.
- R29-07: local comment creation advanced server revision but UI comment sync
  did not update workspace revision; next snapshot was rejected stale.
- `src/ui/apply.rs`, `src/ui/apply/comments.rs`, `src/ui/apply/remote.rs`.

## Acceptance criteria

- **Given** a local comment create/state/delete succeeds, **then** the active
  and committed workspace copies receive the server's version and digest.
- **Given** a remote full replacement succeeds, **then** both workspace copies
  carry the accepted revision and digest while later local edits remain pending.
- **Given** a second consecutive remote structural save, **then** it uses the
  first accepted revision/digest and succeeds.
- **Given** remote page save with concurrent peer changes, **then** confirmation
  reconciliation preserves both peer content and local draft.
- **Given** local page duplication, **then** it uses the incremental page
  command and does not submit a full workspace replacement.

## Test scenarios

- `tests/ui.rs`: incremental revision propagation and duplicate flow.
- `tests/failure_matrix.rs`: concurrent peer/new page reconciliation.
- `tests/client.rs`: `incremental_page_commands_duplicate_trash_restore_and_reorder`.
- Existing remote close/edit/departure regressions.

## Plan and task list

1. Add `set_confirmed_workspace_revision` and
   `apply_confirmed_local_revision` helpers and call them after local mutations.
2. Update remote replace/save confirmation application.
3. Route local duplicate through `duplicate_page_v2` and reconcile the fetched
   workspace.
4. Run UI/remote/client tests.

## Verification

- Green: incremental page command test, revised desktop UI tests and remote
  suite pass; local/remote tests exercise both confirmation paths.
