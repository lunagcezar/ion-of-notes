# Spec 0767: Incremental duplicate, move and page-order commands

## Purpose and scope

Reduce reliance on full-workspace snapshots for everyday structural edits.
Adds v2 commands `POST /api/v2/pages/{id}/duplicate` and
`POST /api/v2/pages/reorder` with client helpers, server use cases and policy
entries. Desktop duplication now calls the incremental duplicate command via
the local client or remote worker instead of mutating the page list and
submitting a full replacement. Page move already had `move_page_v2`; the new
duplicate command regenerates page, block and row identities, records a
version and notifies `PageCreated`.

## Evidence used

- R29 architecture section: duplicate/reorder/move were listed as full-snapshot
  editor operations; duplicate was the remaining local full-replace path.
- Existing `move_page_v2` contract and page/block identity model.

## Acceptance criteria

- **Given** `duplicate_page_v2(id)`, **then** a new page with `(copy)` title,
  fresh block/row ids, preserved content and parent marker is persisted and
  returned without replacing unrelated pages.
- **Given** `reorder_pages_v2(ids)`, **then** an exact page-id permutation is
  accepted, persisted and returned; incomplete/unknown/duplicate ids are
  rejected without mutation.
- **Given** desktop local duplication, **then** the server command runs and
  the confirmed workspace is reconciled; remote duplication is queued through
  the worker and returns the confirmed workspace.
- **Given** existing move-page operations, **then** the v2 command continues
  to validate cycles and persist only the moved tree.

## Test scenarios

- `tests/client.rs`:
  `incremental_page_commands_duplicate_trash_restore_and_reorder`
- Existing desktop duplicate shortcut tests and route policy/OpenAPI tests.

## Plan and task list

1. Add duplicate and reorder use cases, wall-clock version bumps and events.
2. Add v2 handler routes, policy rows and client methods.
3. Route desktop duplicate through the incremental command locally and via
   the remote worker.
4. Run client/UI/route/OpenAPI tests and update API docs.

## Verification

- Green: incremental command regression passes; route policy/OpenAPI tests
  accept the new routes; desktop duplicate test persists the copied page.
