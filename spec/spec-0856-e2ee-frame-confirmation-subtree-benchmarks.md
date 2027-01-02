# Spec 0856: E2EE frame, accumulated confirmation and large subtree benchmarks

## Purpose and scope

Extend the opt-in release benchmark harness with the three R33 performance
scenarios: steady-state encrypted editor frames, one incremental confirmation
after accumulated page mutations, and structural subtree trash/restore/move/
delete operations on large trees. Each benchmark verifies its correctness
invariants (projected encrypted blocks, reconstructed confirmation equals full
workspace, workspace integrity/recomputed digest after subtree deletion) and
remains opt-in behind `ION_OF_NOTES_RELEASE_PERF=1`.

## Evidence used

- R33 performance follow-up: E2EE frame cost, accumulated confirmation delta
  growth and large subtree structural operations were not represented in
  `release_perf`.
- Existing E2EE/AccessKit/remote-save benchmarks in specs 0773/0812 and the
  benchmark methodology in `docs/engineering/benchmarking.md`.

## Acceptance criteria

- **Given** `ION_OF_NOTES_RELEASE_PERF=1`, **then** encrypted editor frames
  render through the real desktop app with configurable block counts, print
  first/steady p50/p95/max frame times and assert every encrypted block is
  projected.
- **Given** accumulated mutations before one confirmation, **then** the
  confirmation stays incremental, includes the expected unique changed pages,
  reconstructs the full workspace exactly and prints bytes/ratio/p50-like
  timing/fallback rate.
- **Given** a large subtree fixture, **then** HTTP trash/restore/move/delete
  complete, return the full affected subtree ids, preserve marker/integrity
  invariants and print per-operation timings for configurable tree sizes.
- **Given** default gates, **then** the benchmarks return immediately without
  the opt-in environment variable.

## Test scenarios

- `tests/release_perf.rs::release_e2ee_encrypted_editor_frame_benchmark`
- `tests/release_perf.rs::release_accumulated_confirmation_benchmark`
- `tests/release_perf.rs::release_large_subtree_structural_benchmark`
- Reduced debug verification:
  `ION_OF_NOTES_RELEASE_PERF=1 ION_OF_NOTES_RELEASE_PERF_E2EE_FRAME_BLOCKS=10 ION_OF_NOTES_RELEASE_PERF_ACCUMULATED_PAGES=20 ION_OF_NOTES_RELEASE_PERF_ACCUMULATED_BATCHES=1,5 ION_OF_NOTES_RELEASE_PERF_SUBTREE_SIZES=20 cargo test --features desktop --test release_perf release_ -- --nocapture --test-threads=1`

## Plan and task list

1. Add encrypted editor frame benchmark with accessibility-cardinality check.
2. Add accumulated confirmation benchmark with reconstruction equality check.
3. Add large subtree structural benchmark with marker/integrity checks.
4. Run reduced debug verification and record full release execution in the R33
   final ledger (spec 0858); update performance roadmap and commit.

## Verification

- Reduced debug run passed:
  - E2EE frames default fixture is 100/250/500 encrypted blocks per page, bounded by the 500 KB encrypted-page request limit; reduced 10 blocks: projected 10, first frame 45.69 ms, steady p50
    4.08 ms / p95 5.11 ms / max 5.37 ms.
  - Accumulated confirmations 1/5 mutations: changed pages 1/5, bytes
    2,967/7,163 vs 21,795-byte workspace, reconstruction equal, fallback 0.
  - Large subtree 20 pages: trash 4.13 ms, restore 3.41 ms, move 3.68 ms,
    delete 2.09 ms with full subtree ids and post-delete integrity.
- Full release matrix execution is recorded in spec 0858.
