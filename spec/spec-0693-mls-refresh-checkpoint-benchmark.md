# Spec 0693: MLS refresh checkpoint scaling benchmark

## Purpose and scope

Provide measurable evidence for R20-11/R20-11 benchmark follow-up: compare
one-baseline MLS refresh checkpoint cost against the legacy per-page checkpoint
loop for growing group counts in the opt-in E2EE benchmark.

## Evidence used

- R20-11 inspection and single-baseline implementation in spec 0690.
- Existing opt-in benchmark `tests/e2ee_perf.rs` (spec 0662).

## Acceptance criteria

- **Given** `ION_OF_NOTES_PERF=1`, **then** the benchmark reports baseline
  checkpoint, legacy per-page total and restore timings for 10 and 50 MLS
  groups.
- **Given** a normal test run without the opt-in variable, **then** the
  benchmark returns early without adding gate time.

## Verification

`ION_OF_NOTES_PERF=1 cargo test --no-default-features --test e2ee_perf -- --nocapture`

Recorded 2026-12-30 debug measurements: 10 groups baseline 35.4 ms vs legacy
347.1 ms; 50 groups baseline 172.5 ms vs legacy 8588.5 ms; restore 35.8 ms /
173.2 ms. These are single debug samples, not production percentiles.
