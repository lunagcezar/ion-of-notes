# Spec 0789: Parametrized operation and failure-state matrix

## Purpose and scope

Close the R30 failure-matrix coverage gap. `tests/failure_matrix.rs` now runs
one parametrized matrix over four mutation operations (page create, full-page
PATCH with edit token, comment create with idempotency identity, and file-upload
create) and four failure states (pre-commit outage, lost response after commit,
truncated success body after commit, and restart after lost commit). Every
combination proves at most one durable effect, preserved edit revision and a
coherent workspace content digest after SQLite reopen.

## Evidence used

- R30 architecture/conformance finding: failure/restart scenarios were
  individual cases rather than a parametrized operation x failure-state matrix.
- Existing specs 0771/0779/0782 persistence continuity and idempotency behavior.

## Acceptance criteria

- **Given** any of the four operations, **when** the first attempt fails before
  commit, **then** the retry commits once and the effect count is one.
- **Given** the server commits but the response is lost, malformed or the
  process restarts before retry, **then** retrying the same request replays the
  committed result without duplicating pages/comments/uploads or reapplying a
  page PATCH edit revision.
- **Given** every matrix case, **then** the final reopened workspace has a
  matching computed revision digest and metadata.
- **Given** the matrix test, **then** it executes in the default core suite
  against real SQLite persistence.

## Test scenarios

- `tests/failure_matrix.rs`:
  `parametrized_operation_failure_matrix_preserves_single_effect` (16
  operation/failure combinations, SQLite reopen checks).

## Plan and task list

1. Add the parametrized matrix with fault-injecting transport and durable
   SQLite open/restart helpers.
2. Cover pre-commit, lost-commit, truncated-success and restart-loss states
   with exact single-effect assertions.
3. Run the failure-matrix suite and commit docs.

## Verification

- Green: all 16 combinations pass (`1 passed`, 6 failure-matrix tests);
  duplicate effects, revision reapplication and digest drift are asserted
  absent.
