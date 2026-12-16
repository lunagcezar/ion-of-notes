# Spec 267 — Measure editing and history in release builds

## Purpose and evidence

The third review identified first mutations and history serialization as
measurable costs. Spec 258 recorded test-profile timings. Optimizations
need a reproducible release-profile baseline with independent history
retention and serialization measurements.

## Acceptance criteria

- Given a release build of the deterministic harness, when the opt-in
  workload runs, then it reports first and steady writes at 100, 5,000 and
  50,000 blocks.
- Given 32 distinct revisions of a 5,000-block page, then the harness
  reports retained history bytes, full history encoding and snapshot
  restoration separately.
- Given results from one host, then the report records the command,
  toolchain, environment and scope without assigning universal thresholds.

## Test scenarios

Run the CPU-only harness in release mode. Confirm each history revision
has a different edited value and that the last snapshot restores it.
The existing correctness suite remains the ordinary gate.

## Plan

- [x] Extend the harness to isolate history retention and export.
- [x] Run the release workload and record the measurements.
- [x] Run the full Cargo suite.

The release workload and full Cargo suite passed. The baseline and the
reproduction command are recorded in the performance roadmap.
