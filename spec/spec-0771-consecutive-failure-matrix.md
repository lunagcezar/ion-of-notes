# Spec 0771: Consecutive failure and restart verification matrix

## Purpose and scope

Add and collect regressions that combine a first failure/confirmation with a
second failure or restart, checking final durable state instead of only the
first response. New `tests/failure_matrix.rs` covers concurrent peer edit +
stale replacement across SQLite reopen and peer page creation + local
duplicate confirmation reconciliation; existing suites cover snapshot write vs
outcome failure, upload recovery + changed file + comment failure, replay
refresh outage + retry, comment resolve replay outage and session scope.

## Evidence used

- R29 testing recommendation for consecutive fault combinations.

## Acceptance criteria

- **Given** concurrent peer PATCH + stale full replacement, **then** rejection
  preserves both edits through SQLite reopen.
- **Given** peer page creation plus local duplicate pending, **then**
  reconciliation keeps both pages and confirmed revision/digest.
- **Given** the combined matrix, **then** every row maps to an automated
  regression and final durable content is asserted.

## Test scenarios

- `tests/failure_matrix.rs`:
  `concurrent_peer_edit_survives_stale_replacement_and_restart`,
  `confirmation_reconciliation_keeps_peer_page_creation_and_local_duplicate`
- Existing `snapshot_submission_persists_effect_and_outcome_atomically`,
  `recovered_upload_cache_keeps_original_content_identity`,
  `replay_projection_refresh_failure_keeps_pending_intent`,
  `replayed_comment_creation_never_returns_historical_projection`,
  `comment_submission_registry_is_bounded_protected_and_session_scoped`.

## Plan and task list

1. Add failure-matrix integration tests.
2. Map existing combined regressions in docs/spec.
3. Run core/desktop suites.

## Verification

- Green: both new failure-matrix tests pass and existing combined-failure
  regressions are green.
