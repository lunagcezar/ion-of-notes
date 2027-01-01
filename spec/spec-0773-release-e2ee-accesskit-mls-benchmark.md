# Spec 0773: Release-mode E2EE, AccessKit and MLS benchmark harness

## Purpose and scope

Add an opt-in release benchmark `tests/release_perf.rs` covering E2EE conflict
block comparison, encrypted catalog encrypt/decrypt, MLS catalog group creation
and desktop AccessKit frame projection at configurable block/group counts
(100/1,000/5,000 blocks and 50/200/1,000 MLS groups by default). It complements
the existing `tests/e2ee_perf.rs` catalog/device/history and mixed-failure MLS
benchmarks with release-profile instructions.

## Evidence used

- R29 roadmap P2 and E2EE verification notes: release-mode evidence pending.

## Acceptance criteria

- **Given** `ION_OF_NOTES_RELEASE_PERF=1`, **then** the E2EE/MLS benchmark
  prints timings for configured sizes; without it it returns immediately.
- **Given** the desktop feature, **then** the AccessKit frame projection
  benchmark renders frames through the production app and prints elapsed time.
- **Given** default gates, **then** release benchmarks are opt-in and do not
  affect normal test timing.

## Test scenarios

- `ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture`

## Plan and task list

1. Add opt-in release benchmark harness with configurable size env vars.
2. Document record/deferred status in performance roadmap and spec.

## Verification

- Opt-in harness compiles and a reduced release run
  (`ION_OF_NOTES_RELEASE_PERF_BLOCKS=100`,
  `ION_OF_NOTES_RELEASE_PERF_GROUPS=10`) passed: conflict comparison <0.01 ms,
  encrypted catalog 50/200/500 pages encrypt 0.29/1.13/2.34 ms and decrypt
  0.41/1.64/2.57 ms, 10 MLS groups 0.70 ms. Full default sizes and the desktop
  AccessKit release run remain available but unrun in this session.
