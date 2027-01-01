# Spec 0803: Classify local comment failures and protect registry capacity

## Purpose and scope

Close R31-09. Shared comment error classification now distinguishes definitive
server rejections, local pre-request rejections (`Encode`, missing token,
local pending/attachment limit) and retryable/ambiguous failures. A fresh local
rejection (for example a missing or oversized attachment) removes the retained
submission instead of creating a protected outcome-unknown entry, so repeated
bad local inputs cannot fill the bounded registry. If the same operation
already had an outcome-unknown state, a later local rejection preserves that
previous uncertainty rather than downgrading it.

## Evidence used

- R31-09: 64 missing-file submissions were classified retryable, retained as
  outcome unknown with no expiry, and blocked a valid new comment submission.
- `src/client/comments.rs`, `src/ui/apply/comments.rs`,
  `src/ui/comment_submissions.rs`.

## Acceptance criteria

- **Given** a missing file or local size/encode error before any request,
  **then** the error classifies as `LocalRejected`, not retryable.
- **Given** repeated fresh local rejections, **then** no protected registry
  entries remain and a subsequent valid submission succeeds.
- **Given** a server validation/auth/not-found error, **then** classification
  remains `Permanent` and the submission is cancelled.
- **Given** a local rejection after an earlier outcome-unknown attempt, **then**
  the prior uncertainty remains protected until confirmation/reconciliation.
- **Given** queue-full on a first attempt, **then** settled-failure behavior
  remains evictable while prior uncertainty is still preserved.

## Test scenarios

- `tests/ui.rs::local_comment_rejections_do_not_fill_or_block_the_registry`
- `tests/client.rs::shared_comment_error_classification_separates_permanent_and_retryable`
- Existing registry protection/budget tests.

## Plan and task list

1. Add red UI regression performing 64 missing-attachment submissions followed
   by a valid comment.
2. Add `LocalRejected` classification, stage-aware failure handling and expose
   `submit_comment` for direct desktop integration testing.
3. Run UI/client comment regressions and commit docs.

## Verification

- Red compile/behavior before exposure showed missing-file intents retained as
  unknown and blocking capacity; final green test has entries 0,
  outcome_unknown 0 and valid comment accepted; classification tests pass.
