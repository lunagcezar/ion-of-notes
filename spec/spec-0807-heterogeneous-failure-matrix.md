# Spec 0807: Failure matrix with heterogeneous intermediate operations

## Purpose and scope

Close the R31 test-matrix recommendation for interactions between different
operation kinds. A new parameterized failure-matrix chain test verifies final
durable state and coherent digest after: valid reorder -> restart; CRDT update
-> stale PATCH; subtree trash/restore chains -> final child trash and parent
marker removal; and full replacement -> stale PATCH. Dedicated regressions
continue to cover client-side chains (descendant lifecycle slots, conflict
autosave suspension and comment registry capacity/recovery).

## Evidence used

- R31 §13: homogeneous 4x4 failure matrix should add heterogeneous intermediate
  operation dimensions where the new cross-mechanism defects appeared.
- R31 candidate matrix rows and specs 0795–0804 regressions.

## Acceptance criteria

- **Given** each heterogeneous chain, **then** the final workspace matches
  expected order/title/text/trash/marker state after SQLite reopen.
- **Given** every chain, **then** recomputed workspace digest matches the
  persisted digest.
- **Given** stale PATCH after CRDT/replacement, **then** status 400 preserves
  newer content.
- **Given** client-side chains, **then** dedicated regression tests cover
  lifecycle slot, conflict suspension and comment recovery interactions.

## Test scenarios

- `tests/failure_matrix.rs::heterogeneous_intermediate_operation_matrix_preserves_final_state`
- Dedicated cross-mechanism tests from specs 0795–0804.

## Plan and task list

1. Add the heterogeneous chain loop with real SQLite reopen checks.
2. Verify each expected final state and digest; document client chain coverage.
3. Run failure-matrix suite and commit docs.

## Verification

- Green: all four server chains pass with coherent digest across reopen;
  dedicated client lifecycle/conflict/comment chains remain green.
