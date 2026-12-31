# Spec 0741: Reconcile uncertain commits with their durable outcome

## Purpose and scope

Close R25-01: when an asynchronous write transaction committed but its
acknowledgement was lost, the server restored the previous in-memory baseline
and then rejected the reload because the durable revision was ahead. Every
later request stayed blocked with 503 until restart. Recovery now preserves
the pending mutation identity and deferred effects, accepts a higher durable
revision only when a matching durable outcome proves that exact mutation
committed, and rejects unexplained revisions.

## Evidence used

- R25-01 reproduction: SQLite persisted version 1 and the requested page, the
  adapter returned an error after commit, and every retry stayed at 503 until
  restart.
- Specs 0724, 0731 and 0732 async durability, fail-closed recovery and deferred
  publication.

## Acceptance criteria

- **Given** a durable commit with a lost acknowledgement, **then** the server
  reconciles the matching outcome, publishes its deferred effects and returns
  the original successful response instead of blocking.
- **Given** a temporary reload outage after that commit, **then** the first
  request may return 503, but the next retry reconciles the durable outcome
  and replays the resource without restarting.
- **Given** reconciliation succeeded, **then** independent keyed mutations
  work again and restart replay returns the same resource.
- **Given** a durable workspace/collaboration revision ahead of the baseline
  without a matching durable outcome, **then** recovery remains closed and
  rejects the state.
- **Given** a real rollback with no durable outcome, **then** existing
  fail-closed retry and recovery behavior remains unchanged.

## Test scenarios

- `tests/persistence.rs`:
  `committed_async_write_with_lost_acknowledgement_recovers_without_blocking`
- Existing R24 persistence recovery and deferred-publication regressions.

## Plan and task list

1. Add the red SQLite adapter test that commits then returns an error, plus a
   temporary reload outage and restart/independent-mutation checks.
2. Preserve the pending mutation identity, baseline revisions and deferred
   effects across failed reloads.
3. Accept an ahead revision only when the durable outcome fingerprint and both
   committed revisions match; otherwise fail closed.
4. Publish confirmed deferred effects, confirm the worker and expose replay;
   update docs/changelog/index.

## Verification

- Red: the first commit-confirmed request returned 503 and stayed blocked.
- Green: persistence suite passes (15 tests), including commit-confirmed
  replay, temporary outage recovery, independent mutation and restart.
