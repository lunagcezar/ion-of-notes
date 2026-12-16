# Spec 270 — Measure concurrent collaborative editing

## Purpose and evidence

The earlier benchmarks isolate one edit or one version at a time. The
third review requested a representative mixed workload through the
shipping transport with a real persistence adapter.

## Acceptance criteria

- Given two concurrent Yrs editors and two readers, then the loopback
  API can apply edits to the same page while reads continue.
- Given completed requests, then every edit is present both in the
  API projection and in the reopened SQLite store.
- Given measurement output, then timings are grouped by operation and
  the fixture and limitations are documented.

## Test scenarios

The opt-in release harness starts the Axum adapter on an ephemeral
loopback port, drives synthetic HTTP requests with the normal client,
reopens the SQLite file and checks all edits. The workload uses no
external services and has no latency assertion.

## Plan

- [x] Add a real-listener concurrent workload to the performance harness.
- [x] Run the release workload and record latency and correctness.
- [x] Run the full Cargo suite.

The release run completed all 32 edits and 72 reads. All edit markers
survived SQLite reopen. The full suite passed after synchronizing the
remote departure fixture with completion of its initial CRDT bootstrap.
