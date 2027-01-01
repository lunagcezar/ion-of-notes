# Spec 0782: Comment submission lifecycle protection and progress budget accounting

## Purpose and scope

Close R30-07 and R30-08. Retained comment submissions now have explicit
lifecycle states. In-flight submissions and submissions whose server outcome
is unknown remain protected from eviction and expiry, preserving their
operation identity so a retry cannot duplicate a committed upload or comment.
Byte accounting is recomputed and enforced on every progress update, including
growth from upload/comment confirmation metadata; over-budget growth keeps the
previous idempotent snapshot instead of exceeding the configured budget or
evicting protected intents.

## Evidence used

- R30-07: after a failed/uncertain submission, the registry marked the entry
  settled and a later submission evicted it; retrying the same comment created
  a new operation id and duplicated the confirmed comment.
- R30-08: `store_failure` replaced an existing entry's byte count without
  checking the configured byte budget, allowing `stats.bytes` to exceed
  `max_bytes`.
- `src/ui/comment_submissions.rs`, `src/ui/apply/comments.rs`.

## Acceptance criteria

- **Given** a failed attempt whose outcome may be unknown, **then** its
  registry entry is `OutcomeUnknown`, is not evictable and does not expire,
  and resuming the same intent returns the same operation id.
- **Given** a failure known not to have reached the server, **then** the entry
  is `Settled`, evictable and expirable under pressure/retention.
- **Given** in-flight, pending-projection or outcome-unknown entries fill the
  registry, **then** a new intent fails closed instead of evicting them.
- **Given** a progress update changes the estimated submission bytes, **then**
  the registry applies the delta, evicts only settled entries if growth needs
  room, and never reports bytes above the configured budget; if the new
  progress cannot fit, the previous idempotent snapshot is retained.
- **Given** scope changes, cancellation or confirmed completion, **then**
  entries are removed deterministically.

## Test scenarios

- `tests/ui.rs`:
  `comment_submission_registry_protects_unknown_outcomes_and_accounts_budget`
- Updated `tests/ui.rs`:
  `comment_submission_registry_is_bounded_protected_and_session_scoped`
- Existing local/remote composite comment regression suites.

## Plan and task list

1. Add red registry regression for unknown-outcome protection and over-budget
   progress growth.
2. Add explicit lifecycle states, settled-only eviction/expiry, protected
   counters and budget-enforced progress updates; classify queue-send failures
   as settled while uncertain failures stay outcome unknown.
3. Run UI/client/remote comment tests and commit docs.

## Verification

- Green: both registry regressions pass; unknown outcomes stay protected and
  resumable with the same operation id, and over-budget progress keeps bytes
  within the configured budget.
