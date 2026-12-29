# Spec 467 — Review ledger completeness and operational reassessment

## Purpose and scope

Resolve the twelfth-review documentation finding R12-11 and reassess the two
eighth-review items still marked "Recheck" in the ledger (R8-10 CI benchmark
baseline cache and R8-12 restore interruption coverage). The review ledger now
preserves original identifiers, separates specification links into a dedicated
column for R8 and R12 tables, records current dispositions, and is enforced by
automated completeness checks. No additional production behavior changes are
introduced; R8-11 is recorded as mitigated with a documented residual.

## Evidence

- `docs/review-response.md` R8 table used a combined "Specs and evidence"
  column; R12 table had no spec column.
- R8-10 remained "Recheck" despite spec 419's environment-aware comparator and
  workflow baseline refresh input.
- R8-12 remained "Recheck" despite `tests/release.rs` interrupted-destination
  tests and marker/staging publication checks.
- `tests/docs.rs` validated 13 R8 and 11 R12 IDs and spec links, but not the
  separate spec column or reject reflection.

## Acceptance criteria

- Given the R8 table, then R8-01..R8-13 each appear exactly once, keep their
  original descriptions, have non-empty status and link specifications in a
  dedicated `Spec` column.
- Given the R12 table, then R12-01..R12-11 each appear exactly once with a
  dedicated `Spec` column and non-empty disposition; linked specs are indexed
  as implemented.
- Given the original extra cluster/runtime work, then it remains in a
  non-`R8-NN` "Additional work" row, never reusing R8-07.
- R8-10 reassessment: comparator validates schema, profile, OS, CPU, threads
  and fixture; incompatible environments fail closed; the workflow cache key
  names the runner-image family and requires explicit `refresh_baseline`
  bootstrap after a runner hardware change. No silent stale comparison.
- R8-12 reassessment: source marker validation, exclusive staging, existing
  destination refusal and interrupted destination preservation are executed by
  `tests/release.rs`; a process-kill during external copy corresponds to an
  incomplete staging/destination boundary rather than overwriting targets.
- R8-11 status: submission immutability and close departure ownership are
  fixed by spec 464; extracting a single dedicated UI controller and narrow
  projection remains documented incremental organization work.
- Consolidated ledger round 8/10/11/12 statuses no longer report stale open
  findings without qualification.

## Test scenarios (written before implementation)

1. `tests/docs.rs` `eighth_and_ninth_review_ledgers_match_implemented_specs`:
   existing 13 R8 / 11 R12 ID uniqueness and spec-link checks, plus dedicated
   spec-column, non-empty status/disposition, R12 implemented-spec and
   non-R8 "Additional work" assertions.
2. `tests/docs.rs` documentation link/table checks validate the restructured
   tables.
3. Existing release/deployment/workflow checks remain green.

## Documentation changes

- Restructured `docs/review-response.md` R8 table to
  `ID | Finding | Status | Spec | Evidence | Residual risk`.
- Restructured R12 table to
  `Finding | Observation | Evidence | Spec | Disposition`.
- Updated consolidated ledger rows 8, 10, 11 and 12.
- Recorded operational verification and follow-up scope in
  `docs/engineering/performance-roadmap.md` and `docs/backlog.md`.

## Plan / tasks

- [x] Reconcile historical identifiers and separate spec/evidence columns.
- [x] Reassess R8-10 and R8-12 with concrete evidence and residual scope.
- [x] Extend automated ledger completeness checks.
- [x] Update backlog and performance roadmap notes.
- [x] Run docs and quality gates.
