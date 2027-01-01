# Spec 0781: Logical slot supersession for reversible page commands

## Purpose and scope

Close R30-06. Page lifecycle commands (trash, restore, delete), page moves and
page reorder now attach explicit logical operation slots to their pending client
mutation identities. An older uncertain command for the same logical state is
superseded when a newer command on that slot confirms, so returning to a prior
command value executes a fresh intent instead of replaying an old mutation
receipt.

## Evidence used

- R30-06: a lost trash acknowledgement left the original trash pending key;
  restore completed without superseding it; a later trash reused the old key
  and received the old success receipt while the page stayed restored.
- `crates/ion-client/src/pages.rs`, `crates/ion-client/src/pending.rs` and
  existing spec 0752 operation slots.

## Acceptance criteria

- **Given** a trash request whose response is lost after the server commits,
  **when** restore succeeds and trash is then issued again, **then** the new
  trash uses a fresh operation identity, commits, and leaves the page trashed.
- **Given** a completed restore or trash, **then** older pending intents for
  the same page lifecycle slot are superseded.
- **Given** page move and reorder commands, **then** they use
  `page-parent:{id}` and `page-order` slots so a later confirmed command
  supersedes an older uncertain one for the same logical state.

## Test scenarios

- `tests/client.rs`:
  `trash_restore_trash_executes_a_fresh_logical_intent_after_lost_ack`
- Existing pending-budget, comment-state slot and incremental page command
  tests.

## Plan and task list

1. Add the lost-ack trash -> restore -> trash regression and observe the
   replayed old receipt leaving the page restored.
2. Attach logical slots to trash/restore/delete/move/reorder client mutations
   so successful completion supersedes stale pending intents.
3. Run client/remote pending tests and record the green result.

## Verification

- Red observed: after the second trash the page remained restored.
- Green: the second trash executes a fresh mutation and `get_page_v2` reports
  `trashed = true`; pending stats and existing slot tests stay green.
