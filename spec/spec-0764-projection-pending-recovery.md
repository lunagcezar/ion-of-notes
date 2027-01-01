# Spec 0764: Keep mutation intent open while refreshed projection is pending

## Purpose and scope

Close R29-04 and R29-05. A replayed receipt no longer completes its pending
client identity before the current resource projection is refreshed. If the
refresh read fails, the operation returns an error while retaining its pending
intent so a retry refetches the projection without executing the mutation
again. Comment creation replay no longer falls back to returning a historical
unresolved comment when the refresh fails.

## Evidence used

- R29-04: composite state replay completed/removes pending identity before GET;
  GET outage then allowed retry to execute the business mutation again and
  undo a later reaction/read update.
- R29-05: comment create replay returned historical DTO via
  `unwrap_or(historical)` when current GET failed.

## Acceptance criteria

- **Given** a replayed mutation whose projection refresh fails, **then** the
  client returns an error and keeps the pending slot/key so retry replays the
  same idempotency key and refetches the projection.
- **Given** retry after the refresh recovers, **then** the current projection
  is returned and the pending identity is completed.
- **Given** a replayed comment creation followed by a later resolve and refresh
  outage, **then** no historical unresolved DTO is returned as success; retry
  returns the resolved current comment.
- **Given** fresh successful mutations, **then** existing pending completion
  behavior is unchanged.

## Test scenarios

- `tests/remote.rs`:
  `replay_projection_refresh_failure_keeps_pending_intent`
- `tests/remote.rs`:
  `replayed_comment_creation_never_returns_historical_projection`
- Existing replay projection regression.

## Plan and task list

1. Split v2 decoding from pending completion; leave replayed identities open
   for projection-aware callers.
2. Complete pending intent only after successful comment refresh; remove
   historical success fallback.
3. Add both consecutive-failure regressions and run remote suite.

## Verification

- Green: both tests pass with retry succeeding and zero residual pending
  entries after the projection refresh.
