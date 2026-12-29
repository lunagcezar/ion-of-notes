# Spec 554 - Seventeenth-review study guide, ledger and schema v15 reconciliation

## Purpose and scope

Close the seventeenth review (R17-01 through R17-06) in the review ledger,
current open findings, consolidated findings table, study guide, documentation
index, spec index and AGENTS current-status notes, with automated documentation
completeness checks and honest schema v15 verification boundaries.

## Acceptance criteria

- `docs/review-response.md` adds the seventeenth-review section with one row per
  R17 finding, links every implementing spec, updates current open findings
  with R17-01 through R17-06 and residual risks, and adds consolidated ledger
  row 17 at reviewed commit `eb00b07`.
- `docs/technical-study-guide.md` adds chapter 20 covering renewal operation
  identity, bounded/classified compensation, deferred workspace-cleanup
  recovery, paged/independent-budget maintenance, split deadline tests,
  retained gate logs/committed-range whitespace checks, modularized PostgreSQL
  tests and the measured server-lock hold, with references and an exercise.
- `docs/index.md` and `spec/README.md` cover specs 539-554 and current schema
  v15, linking the seventeenth review and noting that the last recorded Docker
  rolling rehearsal remains schema 6→14 on 2026-12-27 at `df73755` while v15 is
  PostgreSQL integration verified without a recorded schema 6→15 Docker
  rehearsal.
- `docs/testing.md`, `docs/operations/multi-node.md`, `docs/operations/deployment.md`, `docs/backlog.md`,
  `docs/adr/adr-026-publication-identity-retention.md`, `docs/data-model.md`,
  `docs/architecture.md` and `AGENTS.md` reconcile current schema v15, 47
  opt-in PostgreSQL scenarios, bounded/deferred cleanup, maintenance budgets,
  gate logs and test counts.
- `tests/docs.rs` adds
  `seventeenth_review_ledger_and_spec_index_are_complete` asserting the R17
  rows, current-open-findings entries, specs 539-554 files and index rows,
  spec range 554, schema v15 references, study-guide chapter, testing/multi-node
  wording and data-model/architecture documentation.

## Design

Documentation, spec index, changelog and docs-test reconciliation. The
postgres,redis clippy gate also exposed and removed redundant identity casts in
`src/cluster/postgres/ownership.rs` and `tests/multi_node_postgres/retention.rs`
(behavior-neutral; no runtime behavior change). Historical
sixteenth/fifteenth/fourteenth review sections and recorded Docker rehearsal
evidence remain dated historical records.

## Verification

`cargo test --test docs` passes, as do the full core/desktop gates, clippy,
formatting, external PostgreSQL/Redis suites and the committed-range whitespace
check.
