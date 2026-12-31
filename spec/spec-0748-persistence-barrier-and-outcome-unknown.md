# Spec 0748: Persistence barrier and unknown-outcome recovery

## Purpose and scope

Close R26-01 and R26-02: recovery read durable state and confirmed the worker
while a timed-out asynchronous write could still be executing. A late commit
could then be overwritten by a later full snapshot (durable data loss), or an
earlier baseline read could discard the recovery identity and leave the server
blocked after the late commit. Recovery now drains an ordered worker barrier
before reading, treats a non-drained barrier as `OutcomeUnknown` without
discarding recovery context, and rejects stale worker confirmations.

## Evidence used

- R26-01 reproduction: timeout, recovery read baseline, late commit, retry and
  full persistence removed the confirmed page after restart.
- R26-02 reproduction: late commit after an early baseline recovery read left
  all retries at 503 while SQLite had the committed page.
- Specs 0731, 0741 and 0742 async recovery and atomic upload fixes.

## Acceptance criteria

- **Given** a timed-out write is still running, **then** recovery returns
  `OutcomeUnknown`/503 without clearing the pending mutation identity or
  installing a stale snapshot.
- **Given** the delayed write commits, **then** a retry drains the worker
  barrier, reads the matching durable outcome/revisions, installs that state,
  confirms the exact durable revision and returns the original response.
- **Given** the confirmed page, **then** an independent mutation, upload
  creation, full `persist()` and restart keep the page and matching outcome.
- **Given** a stale recovery confirmation with a revision below the worker's
  durable revision, **then** the worker rejects it instead of replacing newer
  durable state.
- **Given** a real rollback, **then** the worker barrier drains, no matching
  outcome exists and the existing fail-closed recovery behavior remains.

## Test scenarios

- `tests/persistence.rs`:
  `delayed_async_commit_after_timeout_recovers_without_losing_confirmed_data`
- Existing R24/R25 persistence recovery and upload atomicity tests.

## Plan and task list

1. Add the red gated SQLite test covering timeout, delayed commit, retry,
   independent mutation, upload, full persistence, restart and replay.
2. Add ordered worker `Barrier` job and monotonic `RecoveryConfirmed` check.
3. Add `OutcomeUnknown` persistence health/result; keep recovery context and
   deferred effects until barrier drains.
4. Run persistence tests; update docs/changelog/index.

## Verification

- Green: persistence suite passes; delayed commit is installed in memory and
  survives full persistence/restart with exactly one page.
