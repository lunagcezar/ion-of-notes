# Spec 0768: Incremental trash, restore and remaining structural paths

## Purpose and scope

Expose explicit v2 trash/restore commands with fresh page versions and
persistence, and retain incremental PATCH/move/text paths for delete/restore,
properties and editor text. Desktop local delete/restore already updates
affected pages through incremental page writes, while the new
`trash_page_v2`/`restore_page_v2` endpoints provide explicit server commands
for API/worker callers. Full replacement remains reserved for import/reset,
catalog transitions and explicit recovery.

## Evidence used

- R29 architecture recommendation: ordinary editor edits should not require
  whole-workspace replacement.
- Existing page PATCH/move and CRDT paths.

## Acceptance criteria

- **Given** `trash_page_v2(id)`, **then** the subtree is marked trashed,
  subpage markers are removed, changed pages record versions and the persisted
  workspace reflects the trash.
- **Given** `restore_page_v2(id)`, **then** the subtree is restored and
  persisted with version records.
- **Given** an unknown page, **then** both commands return not found.
- **Given** ordinary editor property/text/delete/restore flows, **then** they
  use page PATCH/move/CRDT or incremental commands rather than an unrestricted
  full snapshot; duplicate uses spec 0767.

## Test scenarios

- `tests/client.rs`:
  `incremental_page_commands_duplicate_trash_restore_and_reorder`
- Existing UI delete/restore/property/text tests.

## Plan and task list

1. Add trash/restore use cases with change tracking, persistence and events.
2. Add v2 routes/policy and client helpers.
3. Verify existing incremental editor paths and document full-replace scope.

## Verification

- Green: trash/restore roundtrip persists in the command regression; existing
  UI property/text/delete/restore tests pass.
