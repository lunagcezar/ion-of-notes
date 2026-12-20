# Spec 443 - Record the eighth- and ninth-review ledgers

## Purpose and evidence

Resolve R9-07. The central `docs/review-response.md` ledger stops at R7; R8
findings addressed by specs 422-436 are not recorded, and R9 findings need
canonical status mapping.

## Acceptance criteria

- `docs/review-response.md` contains an R8 ledger mapping every R8 finding to
  specs/evidence and an R9 ledger for R9-01..R9-07 with current status.
- `spec/README.md` and `docs/index.md` state the implemented spec range
  consistently, and docs tests derive/check the ledger references.
- No stale "in progress" status remains for implemented specs.

## Test scenarios

- `tests/docs.rs`: R8/R9 ledger sections contain required IDs, spec links and
  spec index statuses are implemented through the current latest spec.

## Plan

- [x] Add R8/R9 ledgers and reconcile status documents.
- [x] Add derived documentation consistency checks.

## Verification

- Green, `cargo test --locked --no-default-features --test docs`.
- `docs/review-response.md` now has R8-01..R8-07 and R9-01..R9-07 ledgers with spec links/evidence, the consolidated ledger includes rounds 5-9, and `spec/README.md`/`docs/index.md` report implemented specs through 443. The docs suite derives ledger links and verifies every referenced spec is indexed as implemented.
