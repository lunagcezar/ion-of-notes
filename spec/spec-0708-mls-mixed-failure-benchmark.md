# Spec 0708: MLS mixed-failure performance benchmark

## Purpose and scope

Add an opt-in benchmark for MLS refresh failure replay across 50/200/1000
groups and 0%/10%/50% failing pages, reporting elapsed time, replay work and
peak RSS so quadratic replay behavior is measurable before further
optimization.

## Evidence used

- R21 performance analysis of `SharingSession::refresh_catalog` baseline
  restore and replay of successful pages on failure.
- Existing opt-in `tests/e2ee_perf.rs` harness.

## Acceptance criteria

- **Given** `ION_OF_NOTES_PERF_MLS_MIXED=1`, **when** the benchmark runs, **then**
  it measures 50/200/1000 groups by default at 0/10/50% failure ratios and
  prints duration, replay operations and peak RSS.
- **Given** `ION_OF_NOTES_PERF_MLS_MIXED_SCENARIOS=50`, **then** a quick
  scenario can be selected without changing code.
- **Given** the default test gate, **then** the benchmark is a no-op unless
  explicitly enabled.

## Test scenarios

- `tests/e2ee_perf.rs`:
  `e2ee_mls_mixed_failure_refresh_benchmark`
- Quick verification command:
  `ION_OF_NOTES_PERF_MLS_MIXED=1 ION_OF_NOTES_PERF_MLS_MIXED_SCENARIOS=50 cargo test --no-default-features --test e2ee_perf mls_mixed -- --nocapture`

## Plan and task list

1. Add the opt-in mixed-failure benchmark with configurable group scenarios.
2. Run the 50-group scenario and record local debug timings in the performance
   roadmap.
3. Update docs and commit.

## Verification

- 50 groups debug run: 0% errors 0.1 ms; 10% errors 873.8 ms (135 replay ops);
  50% errors 4300.4 ms (325 replay ops); peak RSS ~14.6 MiB.
- Default suite leaves the benchmark disabled.
