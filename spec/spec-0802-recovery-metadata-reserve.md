# Spec 0802: Reserve budget space for essential upload recovery metadata

## Purpose and scope

Close R31-08. Every comment submission entry now computes its byte footprint
with a fixed reserve covering bounded recovery metadata (upload/comment ids,
operation identity, attachment digest/length and send fingerprint). Progress
updates replace that reserved allowance with actual metadata instead of adding
on top of it, so an upload-confirmed submission fits the same configured
budget as the initial intent and is retained rather than discarded. Lowering
the configured budget below already-protected entries clamps the effective
bound to their footprint, preserving both budget-invariant reporting and
recovery identity.

## Evidence used

- R31-08: setting the budget to the initial submission size made the updated
  upload-confirmed submission exceed the limit; the registry kept the old empty
  snapshot, losing upload progress, and retry failed to read a moved local file.
- `src/ui/comment_submissions.rs`, `src/client/comments.rs`.

## Acceptance criteria

- **Given** a fresh attachment submission, **then** its footprint reserves the
  bounded metadata capacity needed for recovery progress.
- **Given** the budget is configured to the initial submission footprint,
  **then** storing confirmed upload/attachment/digest progress keeps
  `bytes <= max_bytes` without discarding that progress, and the same
  operation/submission state resumes with the confirmed upload id.
- **Given** a much larger presentation payload, **then** over-budget growth
  still keeps the prior idempotent snapshot and does not evade the byte budget.
- **Given** a budget lowered below protected entries, **then** protected
  recovery state is not evicted and the reported bound reflects its footprint.

## Test scenarios

- `tests/ui.rs::comment_submission_budget_reserves_recovery_progress`
- Existing comment submission protection/budget tests.

## Plan and task list

1. Add recovery-progress budget regression using initial-size budget and
   confirmed upload metadata.
2. Replace additive metadata accounting with reserve-covered recovery metadata
   accounting and clamp budget invariant for protected state.
3. Run register tests and commit docs.

## Verification

- Green: progress update stays within initial-size budget, retains confirmed
  upload id/attachment/state, and existing over-budget and registry tests pass.
