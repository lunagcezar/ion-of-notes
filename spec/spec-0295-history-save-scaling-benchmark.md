# Spec 295 — History save scaling benchmark

## Purpose

Measure the cost of saving a small edit as retained SQLite history grows,
following R5-03. The workload uses the atomic one-page snapshot port that
serves real edits, with file-backed storage and retention enforced.

## Acceptance criteria

- Given 50, 500, 2,500 and 5,000 retained revisions, when one edited page
  and its collaboration snapshot are saved repeatedly, then the harness
  reports per-size save latency percentiles and validates the final state
  after reopening.
- Given a standard test run, when the opt-in benchmark is not enabled, then
  the synthetic workload is skipped.

## Plan and verification

1. Build a fixed-size page fixture with consistent block counts.
2. Measure repeated writes through the normal SQLite snapshot port. Keep
   setup and validation outside timings.
3. Record measurements, hardware context and workload in the performance
   roadmap. Avoid machine-dependent timing assertions.

This is a real file-backed integration benchmark. It adds no application entry
point and has no visual surface.
