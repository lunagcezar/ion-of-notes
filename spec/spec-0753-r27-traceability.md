# Spec 0753: R27 disposition and verification traceability

## Purpose and scope

Record R27 findings R27-01 through R27-08 against specs 0751–0752, record
final gate evidence and explicit deferred/external scope, and keep internal
spec references aligned with the implemented client and persistence specs.

## Evidence used

- R27 review findings and reproduced scenarios.
- Specs 0751 and 0752 implementation/regression tests.

## Acceptance criteria

- **Given** the review ledger, **then** every R27 finding maps to its
  implemented spec and regression evidence.
- **Given** source comments, **then** operation/cache references point to
  spec 0752 instead of historical roadmap numbers.
- **Given** documentation checks, **then** links, tables, spec ranges and
  readiness text are consistent through spec 0753.
- **Given** external or unexecuted checks, **then** they are listed without
  overstating verification.

## Test scenarios

- `cargo test --test docs`
- `bash scripts/bash/check-docs.sh`

## Plan and task list

1. Add R27 disposition rows and update current-findings pointer.
2. Update spec index/range, requirements, changelog and internal references.
3. Run final R27 gates and commit local verification.

## Verification

- R27-01/02/03 closed by spec 0751; R27-04/05/06/07/08 by spec 0752; docs/spec
  ranges updated through 0753.
