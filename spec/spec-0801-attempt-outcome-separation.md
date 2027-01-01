# Spec 0801: Separate current attempt state from durable submission outcome

## Purpose and scope

Close R31-07. The comment submission registry now tracks `attempt_in_flight`
separately from durable `outcome_unknown`. Beginning a retry marks only the
current attempt in flight and never clears prior uncertainty. A retry that
cannot even be queued marks the attempt settled without downgrading an earlier
outcome-unknown operation, so it cannot be evicted under capacity pressure and
duplicate a confirmed comment.

## Evidence used

- R31-07: retry of an outcome-unknown comment marked it InFlight; worker queue
  failure then marked it Settled; another submission evicted it and the final
  retry used a new identity, creating two server comments.
- `src/ui/comment_submissions.rs`, `src/ui/apply/comments.rs`.

## Acceptance criteria

- **Given** a submission failed with unknown outcome, **when** a retry starts,
  **then** its operation identity is reused and it remains protected.
- **Given** that retry cannot be queued to the worker, **then** the entry
  stays outcome-unknown and protected; a second intent fails with capacity
  backpressure instead of evicting it.
- **Given** a fresh submission that never reached the server fails to queue,
  **then** it is settled and may be evicted/expired.
- **Given** stats, **then** `in_flight` counts current attempts and
  `outcome_unknown` counts durable uncertain entrants independently.

## Test scenarios

- `tests/ui.rs`:
  `uncertain_submission_stays_protected_when_retry_cannot_be_queued`
- Existing registry protection/budget and R29/R30 registry regressions.

## Plan and task list

1. Add red registry regression for unknown outcome -> retry -> queue failure
   -> capacity pressure.
2. Replace single lifecycle field with attempt flag plus durable uncertainty;
   preserve unknown on settled failure and compute eviction/expiry/lifecycle.
3. Run UI comment registry tests and commit docs.

## Verification

- Red observed: retry queue failure cleared protection and allowed eviction.
- Green: uncertain entry stays outcome-unknown/protected under capacity
  pressure, stats show entries 1/in_flight 0/outcome_unknown 1, and the same
  operation id resumes.
