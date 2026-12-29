# Spec 0662 — Benchmark E2EE catalog, devices and history

## Purpose and evidence

R19 recommended measuring compile/runtime costs for small and large encrypted
catalogs, device directories and retained histories before further E2EE
optimization.

## Scope

Add opt-in `tests/e2ee_perf.rs` covering 500 encrypted pages, the 64-device
cap with KeyPackage validation and an 80→64 transition history compaction/
round-trip. It prints timings and sizes while asserting correctness only, so
the default deterministic gate stays timing-independent.

## Acceptance criteria

- Given `ION_OF_NOTES_PERF=1`, then the benchmark exercises catalog
  encrypt/decrypt, incremental 10-page decrypt, device enrollment/validation
  and bounded history serialization, printing timings.
- Without the environment flag the test returns without work; default tests
  stay fast and deterministic.
- Results and command are recorded in the performance roadmap.

## Test scenarios

`ION_OF_NOTES_PERF=1 cargo test --offline --no-default-features --test e2ee_perf -- --nocapture`.

## Verification

Run locally on 2026-12-29: encrypt 500 pages 315.8 ms, decrypt 500 pages
271.4 ms, incremental 10-page decrypt 5.3 ms, enroll/validate 64 devices
878.6 ms, history round-trip 0.5 ms (8,885 bytes). Test passed.
