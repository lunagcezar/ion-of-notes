# Spec 285 — Measure retained history through real persistence adapters

## Purpose and evidence

Review finding R4-04 identified that lazy page history moved encoding cost to
the first whole-document history write. The existing benchmark measured
`CollabState` encoding in memory, not the real JSON and SQLite save paths, and
did not report cached bytes and latency separately from append.

## Acceptance criteria

- Given an opt-in release benchmark, then 32 distinct revisions of a
  5,000-block page are saved through the real `WorkspaceServer` JSON and
  SQLite adapters, including cold and warm history persistence.
- Given the first history save, then the benchmark reports retained cached
  bytes, document/database size and cold/warm latency separately from append.
- Given a reloaded history document, then the newest revision restores its
  page content through both adapters.
- Given the normal test suite, then the large benchmark stays opt-in and the
  default gate remains fast.

## Test scenarios

Run `perf_history_persistence_save_path` with `ION_OF_NOTES_PERF=1` in release
mode and one test thread, in addition to the default Cargo suite. The
benchmark asserts round-trip restoration and JSON document equality.

## Plan

- [x] Observe missing cold/warm whole-document history measurements.
- [x] Save a retained history through JSON and SQLite server adapters.
- [x] Record cached bytes, document size and cold/warm latency separately.
- [x] Run the opt-in release benchmark and default suite.

Release measurements (Rust 1.99.1, Windows, single run, temporary stores, one
test thread):

| Operation | Result |
| --- | ---: |
| History append (spec-269 baseline) | 1.0 µs p95 |
| Retained cached bytes after first encoding | 111,173,483 B |
| JSON collab document | 120,730,193 B |
| JSON save path cold history persist | 916.2 ms |
| JSON save path warm history persist | 541.1 ms |
| SQLite database | 125,235,200 B |
| SQLite save path cold history persist | 3,124.8 ms |
| SQLite save path warm history persist | 837.4 ms |
| SQLite history load | 645.9 ms |

The default Cargo suite passed.
