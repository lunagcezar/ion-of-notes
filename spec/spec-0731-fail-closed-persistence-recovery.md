# Spec 0731: Fail-closed asynchronous persistence recovery

## Purpose and scope

Close R24-01: after an asynchronous keyed mutation failed and rolled back, a
failed reload could leave the rejected mutation in memory and a later keyed
mutation persisted it as a stale full snapshot. Persistence health now fails
closed until workspace and collaboration are coherently reloaded from durable
storage and the worker acknowledges the recovered baseline.

## Evidence used

- R24-01 reproduction (10/10): rollback followed by one failed workspace reload
  left one page in memory; retrying with the same key persisted two pages.
- Specs 0724, 0697 and 0718 async durability, outcome atomicity and replay.

## Acceptance criteria

- **Given** an async keyed mutation fails and reloading the workspace or
  collaboration fails, **when** the request returns 503, **then** the rejected
  mutation is not left as the active in-memory state.
- **Given** recovery is incomplete, **when** any retry or independent mutation
  arrives, **then** it fails closed with 503 and cannot persist stale state.
- **Given** workspace reload returns `None`, a different workspace identity,
  or a revision ahead of the failed mutation, **then** recovery remains closed.
- **Given** both workspace and collaboration reload coherently, **when** the
  retry with the same idempotency key arrives, **then** the worker baseline is
  confirmed and exactly one durable page is persisted.

## Test scenarios

- `tests/persistence.rs`:
  `failed_async_recovery_blocks_retries_until_a_coherent_reload_succeeds`
- Existing `async_keyed_mutation_does_not_publish_a_receipt_before_durable_commit`
  and background persistence failure/recovery regressions.

## Plan and task list

1. Add the red SQLite regression with one-shot workspace/collab reload failures
   and an empty reload.
2. Track explicit persistence health (`Healthy`, `ReloadRequired`,
   `RecoveryFailed`) and fail closed while recovery is incomplete.
3. Restore the pre-mutation durable baseline on failure, reload both documents,
   validate identity/revisions, rebuild CRDT state and confirm the worker.
4. Run persistence tests; update docs/changelog/index.

## Verification

- Red: after a failed reload the rejected page remained in `server.workspace`.
- Green: persistence suite passes (13 tests), including same-server retry with
  one durable page after repeated recovery failures.
