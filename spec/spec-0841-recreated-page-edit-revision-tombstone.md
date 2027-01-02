# Spec 0841: Prevent edit-token reuse after page deletion and recreation

## Purpose and scope

Close R33-02 ABA identity reuse. Persist the highest edit revision of deleted
page ids as collaboration tombstones; a newly created or recreated page with
that id starts above the tombstone, rejecting pre-delete PATCH tokens.

## Evidence used

- R33 reproduction: delete `p-start` (revision 0), recreate it at revision 0,
  stale original token overwrote new content.
- Existing server-owned revision normalization (spec 0821).

## Acceptance criteria

- **Given** a deleted page id with revision N, **then** recreating the id
  initializes revision above N.
- **Given** a pre-delete page copy, **then** PATCH is rejected with stale
  revision and new title remains after reopen.
- **Given** tombstones serialized with `CollabState`, **then** they survive
  SQLite/PostgreSQL persistence and backup/restore.

## Test scenarios

- `tests/client.rs::recreated_page_rejects_pre_delete_edit_token`
- Sequence/durability suites extended in specs 0844/0855.

## Plan and task list

1. Add serialized `page_revision_tombstones` to `CollabState`.
2. Record tombstones for removed pages at mutation boundary and use
   `initial_page_edit_revision` for new pages.
3. Verify red/green ABA rejection and commit.

## Verification

- Red test failed: recreated page revision remained 0.
- Green test passed: recreated page revision advanced above deleted revision
  and stale pre-delete PATCH was rejected.
