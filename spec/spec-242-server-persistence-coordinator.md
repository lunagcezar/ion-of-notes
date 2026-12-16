# Spec 242 — Server persistence coordinator

## Purpose and evidence

The architecture review findings A-02 and P-04 identify the server facade
as the owner of queue mechanics and identify collaboration-only writes
that bypass the same writer.

## Acceptance and test plan

- Given an enabled background writer, when a collaboration-only save
  runs, then it uses the writer and returns the adapter result.
- Given an incomplete workspace write, when a collaboration-only write
  succeeds, then it cannot advance or repair the workspace revision.
- Given synchronous operation, the same injected stores retain their
  current write behavior.

The public persistence and collaboration integration suites exercise
ordering, shutdown, adapter errors and restart behavior. No startup or
listener wiring changes.

## Tasks

- [x] Observe a failing public collaboration write test.
- [x] Extract the adapter and queue mechanics.
- [x] Share the queue with collaboration-only writes.
- [x] Run the full suite.
