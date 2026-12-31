# Spec 0747: R25 disposition and verification traceability

## Purpose and scope

Record the R25 review dispositions for specs 0741–0746, connect the findings to
their regression evidence and state the remaining external/deferred items
honestly.

## Evidence used

- R25 review findings R25-01 through R25-06 and their reproductions.
- Specs 0741–0746 implementation and tests.

## Acceptance criteria

- **Given** the review ledger, **then** R25-01 through R25-06 map to their
  implemented specs and tests.
- **Given** the docs gate, **then** links, tables, spec ranges and readiness
  text are consistent through spec 0747.
- **Given** deferred/external work, **then** it is listed without claiming
  validation that was not run.

## Test scenarios

- `cargo test --test docs`
- `bash scripts/bash/check-docs.sh`

## Plan and task list

1. Add R25 disposition rows and update current-findings pointer.
2. Update index/requirements/changelog and run final R25 gates.
3. Commit local verification.

## Verification

- R25 specs 0741–0746 implemented; docs/index/spec ranges updated through 0747.
