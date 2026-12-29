# Spec 560 - Larger opt-in benchmark reruns and performance-residual reconciliation

## Purpose and scope

Close the remaining opt-in benchmark evidence item and reconcile the shared
performance-roadmap, review ledger, study guide, AGENTS and documentation
checks after the live residual fixes in spec 559.

## Acceptance criteria

- Rerun `tests/postgres_perf.rs::postgres_clustered_request_path_matrix` with
  `ION_OF_NOTES_POSTGRES_PERF=1` and scenario selectors covering small
  (`clustered_small`), typical (`clustered_typical`) and larger
  (`clustered_large`) workloads; assert fixture/final state, zero warm loads,
  exact cold/recovery full loads and page-delta peer-invalidated loads with
  zero full snapshot loads.
- Rerun the PostgreSQL amplification matrix `large` scenario with baseline COPY
  reuse (`full_workspace_replace`) and record duration/allocation/WAL/rows.
- Rerun the CRDT generation reconstruction benchmark and record the in-place
  replacement improvement and repeated-replacement allocation stability.
- `docs/engineering/performance-roadmap.md` records the reruns, dates/environment,
  comparisons against prior baseline tables and explicit remaining boundaries.
- `docs/review-response.md` current open findings, R15/R16 residual rows and
  consolidated ledger row 17 close the four performance residuals with evidence
  and residual limits.
- `docs/index.md`, `docs/requirements.md`, `docs/architecture.md`,
  `docs/operations/multi-node.md`, `docs/testing.md`, `docs/technical-study-guide.md` and
  `AGENTS.md` reflect the closed residuals (page-marker deltas, baseline COPY
  reuse, in-place CRDT updates, 51 PostgreSQL scenarios) and remaining
  fallback/Android boundaries.
- `tests/docs.rs` adds
  `performance_residual_closure_and_larger_benchmarks_are_documented` asserting
  specs 559-560, index rows, roadmap measurements, testing counts and study
  guide chapter 22.
- `tests/common/mod.rs::temp_dir` clears a stale directory left by a previous
  process with a reused PID so desktop visual-matrix tests that expect a fresh
  workspace remain deterministic across repeated local gate runs.
- Core/desktop/default gates, clippy matrices, required PostgreSQL/Redis suite
  and docs/whitespace gates pass.

## Design

Evidence and documentation reconciliation for spec 559 plus the benchmark
harness runs; no additional production behavior beyond test/benchmark
assertions and the test temporary-directory hygiene fix needed by the desktop
gate.

## Verification

Diagnostic runs on 2026-12-27 (Windows x86_64 debug test profile, disposable
PostgreSQL 16.16, 20 samples per workload) passed:

- `clustered_small`, `clustered_typical` and `clustered_large` asserted fixture
  cardinality, final titles, final CRDT text and zero full loads during
  peer-invalidated reads with 20 page-delta loads each (typical 71.37 ms p50 /
  114.98 ms p95 / 7,993,498 B average; large 294.65 ms p50 / 395.88 ms p95 /
  15,692,156 B average).
- Amplification `large` full replacement measured 426.93 ms / 11,644,472 B
  allocation (down from 280.63 MB / 3,134.60 ms in spec 495 and 43.5 MB after
  spec 503); scoped writes stayed at 41-53 ms.
- CRDT generation reconstruction measured 401.4 ms / 20,809,421 B for the
  5,000-block page (versus 944.4 ms / 78,483,744 B), and repeated replacements
  stayed flat at 85,783 -> 85,825 B allocation.

Full gate output is recorded in the commit verification report. Detailed
measurements are in `docs/engineering/performance-roadmap.md` section 21.

## Residual limitations

Adapters without page markers fall back to coherent snapshots; newly parsed
explicit full-snapshot blocks serialize once; synced CRDT documents retain
history proportional to actual edits; physical Android device checks remain
pending.
