# Spec 297 — Compare JSON and SQLite desktop-style saves

## Purpose

Run the same retained-history workload against two local persistence paths.
The JSON path saves its workspace and collaboration files through the current
desktop adapters. The SQLite path saves the changed page and collaboration
snapshot in one transaction.

## Acceptance criteria

- Given the fixture from spec 295, when the same edit sequence is saved on the
  same host and build profile, then both storage paths report latency percentiles.
- Given completion of either series, when the files reopen, then the final
  workspace and history match the submitted values.

## Plan and verification

Reuse the fixture and timers and run both workloads sequentially. Record what
the measurements include and their limitations. This opt-in integration
benchmark introduces no binary entry point and has no visual surface.
