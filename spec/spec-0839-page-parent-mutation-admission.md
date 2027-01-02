# Spec 0839: Reject create/move mutations with trashed or invalid parents

## Purpose and scope

Close R33-01 for page creation and movement. Reject creating a page under a
trashed parent and moving a page under a trashed or missing parent before any
workspace mutation, preventing accepted commands from producing states that
block backup publication.

## Evidence used

- R33 reproductions A/B: create/move under trashed parent succeeded then
  `backup_workspace` failed with `active page ... has a trashed parent`.
- Shared integrity validator from spec 0823.

## Acceptance criteria

- **Given** a trashed parent, **then** create under it returns validation error
  and leaves workspace/version unchanged.
- **Given** a trashed or missing parent, **then** move returns validation error
  and leaves workspace unchanged.
- **Given** subsequent valid operations and backup/restore, **then** workspace
  stays coherent.

## Test scenarios

- `tests/client.rs::create_and_move_reject_trashed_or_invalid_parents_without_mutation`
- Existing structural sequence and backup/restore suites.

## Plan and task list

1. Reject trashed parent in create page use case before mutation.
2. Reject trashed/missing parent in move use case before marker/tree mutation.
3. Verify red/green behavior and commit.

## Verification

- Red test failed because create under trashed `p-home` was accepted.
- Green test passed: create/move rejected without workspace change and parent
  state preserved.
