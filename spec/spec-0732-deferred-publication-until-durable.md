# Spec 0732: Publish workspace effects only after durable acknowledgement

## Purpose and scope

Close R24-02: asynchronous keyed mutations published realtime change events,
CRDT resets, snapshots, comments and webhook events before the persistence
flush confirmed the write. A rejected mutation could therefore announce a
sequence/page identity that never existed, followed by a valid mutation
reusing the same sequence. Observable effects are now queued with the mutation
and committed only after the durable barrier succeeds.

## Evidence used

- R24-02 reproduction (10/10): two page creations with different ids were
  observed at sequence 1 while only one page was durable.
- Specs 0724 and 0731 durable async acknowledgement and fail-closed recovery.

## Acceptance criteria

- **Given** an async keyed mutation whose durable flush fails, **when** the
  server returns 503, **then** no realtime change, CRDT reset, snapshot,
  comment notification or webhook domain event from that mutation is emitted.
- **Given** the mutation is retried and becomes durable, **then** exactly one
  sequenced change is emitted for the committed page with the next sequence.
- **Given** the mutation is synchronous or already durable, **then** effects
  are published immediately after the write commits.
- **Given** a deferred mutation fails and recovery reloads the baseline,
  **then** the queued effects are discarded and never replayed later.

## Test scenarios

- `tests/persistence.rs`:
  `rejected_async_keyed_mutation_does_not_publish_realtime_effects`
- Existing async persistence, CRDT and realtime suites.

## Plan and task list

1. Add the red realtime subscriber regression with one rejected keyed page
   creation followed by a successful retry.
2. Queue realtime changes, CRDT resets, snapshots, comment events and domain
   webhook events while a keyed async mutation is pending.
3. Discard queued effects on failure/recovery and publish them only after the
   durable flush and receipt preparation boundary.
4. Run persistence tests; update docs/changelog/index.

## Verification

- Red: the rejected mutation emitted a `Change` event at sequence 1.
- Green: persistence suite passes (14 tests); only the durable retry emits one
  sequence-1 change.
