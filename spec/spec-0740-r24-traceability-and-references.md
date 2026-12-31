# Spec 0740: R24 traceability and specification references

## Purpose and scope

Record the R24 review dispositions for specs 0731–0739 and repair stale
internal specification references called out by the review, without changing
runtime behavior.

## Evidence used

- R24 review section 13.2 listed stale comments in `ion-client`,
  `ion-model/src/text_edit.rs` and `ion-model/src/block.rs`.
- Specs 0731–0739 implementation and regression evidence.

## Acceptance criteria

- **Given** the review ledger, **then** each R24 finding R24-01 through R24-09
  maps to its implemented spec and regression evidence.
- **Given** internal comments about bounded text diff, plain-text editing
  capability and pending mutation storage, **then** they reference the current
  specs 0727, 0726 and 0736/0739 respectively.
- **Given** packaging documentation, **then** it describes the idempotent
  fallback recovery from spec 0737.
- **Given** the docs gate, **then** spec index ranges and ledger links are
  consistent through spec 0740.

## Test scenarios

- `cargo test --test docs` validates links, tables, spec range and ledger
  consistency.
- `bash scripts/bash/check-docs.sh`.

## Plan and task list

1. Add the R24 disposition table and update current-findings pointer.
2. Fix stale spec references and packaging fallback documentation.
3. Run docs tests/checks; commit.

## Verification

- Documentation gate passes with the R24 disposition indexed through spec 0740.
