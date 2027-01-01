# Spec 0776: Transactional page reorder validation

## Purpose and scope

Close R30-01. Page reordering validates cardinality, uniqueness and exact
membership against the current page collection before moving any page. A
rejected reorder leaves pages, blocks, comments, indices, revision and digest
unchanged and cannot contaminate a later legitimate write or restart.

## Evidence used

- R30-01: duplicate/unknown id in a five-page reorder returned 400 but
  recovered only the untransferred pages, dropping four pages; a later rename
  persisted the loss to SQLite.
- `src/server/usecases/pages.rs::reorder_pages`.

## Acceptance criteria

- **Given** a reorder with the wrong length, duplicate id in any position, or
  unknown id, **then** validation fails before mutating workspace pages.
- **Given** a rejected reorder followed by a legal workspace change, **then**
  the workspace still has its complete pages, blocks, comments, index,
  revision and content digest.
- **Given** a valid exact permutation, **then** it persists and survives
  restart with matching revision/digest.

## Test scenarios

- `tests/persistence.rs`: `rejected_reorder_preserves_complete_workspace_after_write_and_restart`
- Existing `tests/client.rs::incremental_page_commands_duplicate_trash_restore_and_reorder`.

## Plan and task list

1. Add the red regression with duplicate/unknown ids, later write and SQLite reopen.
2. Validate the permutation fully before draining/reordering pages.
3. Run reorder/persistence tests and record the exact preserved state.

## Verification

- Green: all invalid permutations preserve five pages/blocks/comments and a
  later rename persists the full workspace after SQLite reopen; valid reorder
  regression remains green.
