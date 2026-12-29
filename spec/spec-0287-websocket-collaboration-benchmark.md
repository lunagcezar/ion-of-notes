# Spec 287 — WebSocket collaboration benchmark

## Purpose

Extend spec 270's loopback HTTP benchmark to the actual WebSocket collaboration
path. The fifth review retained this item for simultaneous connections,
live delivery, reconnect and memory observation.

## Acceptance criteria

- Given two simultaneous editors and 1, 5, 10 or 25 subscribers, when the
  editors modify one shared page or two independent pages, then every
  subscriber receives both update broadcasts in each measured batch.
- Given one subscriber disconnects and misses a batch, when it reconnects
  with its prior cursor, then the change log delivers both missed changes.
- Given the benchmark is enabled, when a scenario finishes, then the harness
  reports delivery and resume times and observes live Rust allocations.
  Reopening SQLite verifies the final edits.

## Plan and verification

Use real loopback sockets, the authenticated WebSocket CRDT protocol and
file-backed SQLite. Reuse the performance harness allocator and percentile
helper. Keep timing assertions out of the benchmark and use bounded waits to
report protocol failures. The default suite skips this opt-in workload.
