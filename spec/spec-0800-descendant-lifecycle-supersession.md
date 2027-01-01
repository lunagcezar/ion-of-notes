# Spec 0800: Supersede pending intents for all affected subtree pages

## Purpose and scope

Close R31-06. Confirmed trash, restore and delete responses return every
affected page id for the subtree. The client now completes/supersedes pending
logical slots for every affected page (`page-lifecycle:{id}`), not only the
requested root slot. A lost-ack child trash intent is therefore invalidated
when a parent trash or restore is confirmed, so a later child trash executes a
fresh mutation instead of replaying the historical receipt.

## Evidence used

- R31-06: child trash lost acknowledgement, parent trash/restore succeeded,
  then child trash reused the old key, returned the old ids and left the child
  active.
- `crates/ion-client/src/pending.rs`, `pages.rs`, existing spec 0781 slots.

## Acceptance criteria

- **Given** a lost-ack child trash and a confirmed parent trash, **then** the
  child lifecycle pending slot is superseded by the affected subtree ids.
- **Given** parent restore makes the child active, **then** a new child trash
  uses a fresh operation identity and leaves the page trashed.
- **Given** delete operations, **then** affected removed subtree page slots
  are also superseded.
- **Given** existing same-page reversal slots, **then** they continue to work
  and pending stats remain bounded.

## Test scenarios

- `tests/client.rs`:
  `parent_lifecycle_confirmation_supersedes_descendant_lost_ack_intent`
- Existing logical slot lost-ack and incremental page command tests.

## Plan and task list

1. Add red client regression using lost child trash ack + parent trash/restore
   + fresh child trash.
2. Add pending-slot completion for affected page id sets and wire trash/
   restore/delete responses to it.
3. Run client/pending tests and commit docs.

## Verification

- Red observed: final child trash returned success while `trashed` stayed
  false.
- Green: parent confirmations supersede descendant pending slots; fresh child
  trash persists `trashed = true`.
