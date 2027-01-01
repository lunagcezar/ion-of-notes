# Spec 0796: Centralized page edit revisions for every write path

## Purpose and scope

Close R31-02. Every server write that changes an existing page now advances
that page's `edit_revision` at the shared `commit_with_persistence` mutation
boundary, using a copy-on-write baseline workspace and `changes_since` to find
changed pages without rescanning full content. PATCH keeps its explicit
conflict check and single increment; CRDT projection bumps the changed page
before persistence; trash/restore/move/block/database/import/full-replace paths
all invalidate stale page copies through the same revision contract.

## Evidence used

- R31-02: stale full-page PATCHes were accepted after a CRDT update, a trash
  operation and a full workspace replacement because those paths changed page
  content without incrementing the page edit token.
- `src/server.rs::commit_with_persistence`,
  `apply_crdt_update_with_generation`, `src/server/usecases/pages.rs`.

## Acceptance criteria

- **Given** a page is changed by CRDT, trashing, restoring, moving, block or
  property writes, import, or full workspace replacement, **then** its
  `edit_revision` advances before persistence and the new value survives
  SQLite reopen.
- **Given** a client holds a pre-change page copy and sends a full-page PATCH,
  **then** the server rejects it with a stale revision error and preserves the
  newer confirmed content.
- **Given** a page is unchanged, **then** copy-on-write unchanged handles do
  not receive a new revision.
- **Given** recovery reloads durable state, **then** the revision baseline is
  resynchronized so subsequent changes still bump exactly once.
- **Given** workspace PATCH content digest coherence, **then** the updated
  revision and digest persist and recompute consistently.

## Test scenarios

- `tests/failure_matrix.rs`:
  `stale_page_patch_is_rejected_after_crdt_trash_and_full_replace`
- Existing page PATCH revision, trash/restore, movement, block/property and
  snapshot recovery tests.

## Plan and task list

1. Add red three-scenario regression (CRDT, trash, full replace followed by
   stale PATCH); observe status 200 and overwritten content.
2. Add revision baseline tracking, bump changed page revisions at the shared
   commit boundary, bump CRDT page revisions, and resync baseline on recovery.
3. Run failure-matrix and persistence suites and commit docs.

## Verification

- Red observed: stale PATCH after CRDT returned 200 and overwrote confirmed
  CRDT text.
- Green: all three stale scenarios return 400 without applying the stale edit;
  confirmed CRDT/trash/replacement state and digest survive SQLite reopen.
