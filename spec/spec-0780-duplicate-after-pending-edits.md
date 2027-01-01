# Spec 0780: Duplicate a page only after its pending edits are confirmed

## Purpose and scope

Close R30-05. Page duplication now flushes pending source edits before the
duplicate request and waits for the source page's confirmed base when a local
or remote save is still in flight. An immediate Ctrl+D after typing therefore
copies the freshly typed content instead of the previous server snapshot.

## Evidence used

- R30-05: duplicating immediately after typing copied the old server title and
  body because duplicate was not a flush boundary and the remote worker could
  execute the duplicate before the queued save was confirmed.
- `src/ui/commands.rs::forces_flush`, `src/ui/apply/workspace.rs` duplicate
  handler and `src/ui/apply/remote.rs` remote commit state.

## Acceptance criteria

- **Given** pending editor edits to the current or sidebar page, **when** the
  user invokes duplicate (Ctrl+D or menu), **then** pending edits are flushed
  before the duplicate request.
- **Given** a local or remote save/confirmation is still in flight, **then**
  the duplicate request is deferred until the source workspace matches its
  confirmed baseline, and the copy contains the new title and blocks.
- **Given** a persistent local workspace, **then** both the source edit and the
  copy survive reload and SQLite/JSON reopen.
- **Given** a locked, trashed or missing source, **then** no duplicate is
  created.

## Test scenarios

- `tests/ui.rs`: `immediate_ctrl_d_duplicates_the_typed_page_content` (types
  into the title, immediately presses Ctrl+D without waiting for the save
  debounce, and verifies the persisted copy title contains the typed text).
- Existing duplicate/reconcile regressions in `tests/ui.rs`,
  `tests/failure_matrix.rs`, `tests/client.rs` and `tests/persistence.rs`.

## Plan and task list

1. Add the red immediate-Ctrl+D UI regression and observe the copy carrying the
   old title.
2. Mark duplicate commands as flush boundaries and defer duplicate dispatch
   until pending edits are confirmed; retry deferred duplicates from the frame
   loop and remote save completion.
3. Verify the UI regression and desktop/core regressions; commit with docs.

## Verification

- Red observed: the persisted duplicate was `Typed home (copy)` instead of
  `Typed home freshly typed (copy)`.
- Green: `immediate_ctrl_d_duplicates_the_typed_page_content` passes; the
  duplicate uses the confirmed source base and reopens with the typed content.
