# Spec 0795: One pending structural snapshot and failure-blocked dependents

## Purpose and scope

Close R31-01. A workspace may have only one structural desktop snapshot
awaiting durable confirmation; a second snapshot submission is rejected with
`WouldBlock` until the first is confirmed or its failed baseline is recovered.
The background worker also records whether a failure came from a structural
snapshot and rejects every later queued write or collaboration job that could
carry the rejected snapshot's content, keeping the failure latch set until
authoritative recovery confirms the durable baseline.

## Evidence used

- R31-01: two snapshots queued behind a blocked worker; the first transaction
  failed and rolled back, but the second persisted both snapshots' content and
  cleared the worker failure latch.
- `src/server/persistence/{admission,worker,recovery}.rs`,
  `src/server/usecases/workspace.rs`.

## Acceptance criteria

- **Given** a structural snapshot is queued and awaiting its durable result,
  **when** another snapshot is submitted, **then** it fails with
  `WouldBlock` without changing the server or durable state.
- **Given** a structural snapshot transaction fails, **then** the failure
  latch remains set and every later queued full/page/collaboration write is
  rejected rather than persisted with the rejected snapshot's content.
- **Given** the same instance retries after the failure condition clears,
  **then** the durable baseline is reloaded, the first snapshot is accepted
  and persisted once at the next revision, and SQLite reopens with baseline
  page content and coherent digest.
- **Given** a normal successful snapshot, **then** the pending counter returns
  to zero and a later snapshot is accepted normally.
- **Given** non-structural page-write failures, **then** the existing explicit
  full-snapshot recovery path remains available.

## Test scenarios

- `tests/persistence.rs`:
  `only_one_structural_snapshot_may_wait_for_durable_confirmation`
- Existing snapshot atomicity/rejected recovery tests and persistence failure
  tests.

## Plan and task list

1. Add the red gated-snapshot regression; old behavior accepts the second
   snapshot while the first is pending.
2. Track pending structural snapshots in the async writer and reject a second
   submission; mark structural failures in the worker and reject dependent
   writes/collaboration jobs until `RecoveryConfirmed`.
3. Run persistence tests and commit docs.

## Verification

- Red observed: second snapshot was accepted (`Ok`) while the first worker
  transaction was blocked.
- Green: second snapshot returns `WouldBlock`; release/flush of the failed
  first snapshot leaves SQLite at revision 0 baseline; same-instance retry
  recovers and persists revision 1 with original page content and coherent
  digest.
