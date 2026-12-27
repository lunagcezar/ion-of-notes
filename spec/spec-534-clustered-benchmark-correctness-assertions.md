# Spec 534 - Fixture, mutation, final-content and snapshot-count benchmark assertions

## Purpose and scope

Address R16-04 from the sixteenth deep code review. The clustered benchmark
printed timings without proving the fixture dimensions, that mutations were
actually applied, that final CRDT/projected content matched the exact edit
sequence, or that projection reuse/snapshot-load counts matched the workload
expectation.

## Acceptance criteria

- The fixture asserts exact page and block cardinality (`pages * blocks_per_page
  == blocks`) and verifies the seeded workspace read back from PostgreSQL has
  the same page/block counts.
- Sequential, alternating, peer-invalidated and recovery phases assert the
  final page title (including that rejected recovery writes never replace the
  committed title in the projection or durable store).
- The CRDT phase computes the exact expected final text (initial block text +
  incremental edits + full-state edits), decodes the stored authoritative CRDT
  document, and asserts both stored CRDT text and projected workspace block
  text equal that exact string.
- Projection-load counters assert: zero loads for warm reads and sequential
  same-node writes; exactly one load per cold node, per peer-invalidated read
  and per required recovery read.
- The matrix still prints all timing/allocation metrics and exits nonzero on
  any violated assertion.

## Design

Assertions extend the existing `tests/postgres_perf.rs` matrix around the
`BenchmarkStore` counters and public workspace/CRDT read APIs; no production
code changes.

## Verification

The clustered benchmark matrix with `ION_OF_NOTES_POSTGRES_PERF=1` and
`ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=clustered_small` (and additional
scenarios when selected).

## Residual limitations

Assertions verify logical content and load counts, not a byte-for-byte
PostgreSQL physical plan.
