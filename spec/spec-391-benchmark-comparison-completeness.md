# Spec 391 — Benchmark artifact completeness and compatibility

## Purpose and evidence

Resolve sixth-review finding R6-08. `compare_artifacts` iterated only over the
current artifact's scenarios, skipped scenarios missing from the baseline, and
could not distinguish missing coverage, changed units or fixtures, duplicate
scenarios, insufficient samples and invalid baseline values from a clean pass.

## Acceptance criteria

- Given a baseline scenario missing from the current artifact, when artifacts
  are compared, then coverage fails and the missing scenario is reported.
- Given a current scenario with no baseline scenario, when artifacts are
  compared, then it is reported as needing a baseline classification rather
  than silently passing.
- Given duplicate scenario names, an incompatible unit, or a changed fixture
  without explicit approval, when artifacts are compared, then compatibility
  fails with the specific issue.
- Given too few samples or invalid measurements, when artifacts are compared,
  then the comparison is inconclusive with the affected scenario.
- Given a comparable regression above the percentage budget, when artifacts
  are compared, then latency fails; within budget and fully covered comparisons
  pass.
- The opt-in benchmark gate prints the coverage, compatibility and latency
  results separately and fails unless the comparison passes.

## Test scenarios (written before implementation)

- `tests/bench_compare.rs` — table cases for missing baseline coverage, new
  scenarios, duplicate names, unit/fixture mismatch, fixture approval, sample
  and measurement validity, regression and pass.
- `tests/bench_report.rs` — artifact round-trip and optional baseline gate use
  the structured comparison report.

## Design

Keep artifact schema 1 unchanged. Add a structured `ComparisonReport` and
`ComparisonStatus` (`pass`, `needs_baseline`, `inconclusive`, `fail`) in
`src/benchmark.rs`, with explicit lists for missing, new, incompatible and
inconclusive scenarios plus regressions. `compare_artifacts` uses strict
compatibility; `compare_artifacts_with_fixture_approval` explicitly approves a
fixture change for the gate. Coverage failures and latency regressions remain
separate fields, while the overall status is non-pass whenever either fails or
is inconclusive.

## Plan / tasks

- [x] Add structured comparison types and compatibility validation.
- [x] Update the opt-in benchmark gate and regression tests.
- [x] Update the performance roadmap and review ledger.
- [x] Run benchmark, docs and formatting checks and commit the spec.

## Verification

- Red, `cargo test --locked --test bench_compare`: the comparison tests did
  not compile before `ComparisonReport` existed and expected missing scenarios
  to fail instead of being skipped.
- Green, `cargo test --locked --test bench_compare --test bench_report` — 4
  passed.
- Limitation: the scheduled release benchmark and Windows-host baseline refresh
  were not executed in this session; the comparison contract is covered with
  synthetic artifacts.
