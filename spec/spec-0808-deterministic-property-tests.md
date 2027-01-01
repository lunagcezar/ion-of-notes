# Spec 0808: Deterministic property tests for reconciliation and persistence

## Purpose and scope

Add deterministic pseudo-random property coverage without a new dependency.
Generated workspaces verify reconciliation identity (`merge(base, base,
confirmed) == confirmed`), local-preservation (`merge(base, local, base) ==
local`), page-set/order invariants under random confirmed changes and
conflicts, and persistence invariants across 24 generated API mutation chains
(reorder, PATCH, trash/restore, create) where every step recomputes digest and
requires reopened SQLite state to equal in-memory server state.

## Evidence used

- R31 §13: project complexity justifies deterministic property tests for
  persistence, reconciliation, revision, reorder, trash and recovery invariants.
- Existing deterministic fixtures and failure-matrix infrastructure.

## Acceptance criteria

- **Given** generated base/local/confirmed workspaces, **then** reconciliation
  identity and local-preservation properties hold; conflicts retain the page
  set; merged results preserve all page ids without duplicates.
- **Given** generated mutation chains, **then** every action returns 2xx,
  digest matches recomputed content and reopened SQLite state equals the
  in-memory workspace.
- **Given** fixed seeds, **then** failures are reproducible and tests remain
  in the default core gate.

## Test scenarios

- `tests/failure_matrix.rs::deterministic_property_invariants_hold_for_generated_workspaces`

## Plan and task list

1. Add deterministic xorshift generator, generated reconciliation property
   loop and generated persistence mutation loop with reopen comparison.
2. Run property/failure-matrix tests and commit docs.

## Verification

- Green: 40 reconciliation property iterations and 24 server mutation/reopen
  steps pass with coherent digests and no state divergence.
