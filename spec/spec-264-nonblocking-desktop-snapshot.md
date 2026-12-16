# Spec 264 — Acknowledge desktop snapshots without blocking the frame

## Purpose and evidence

Review finding R3-05 identified synchronous full snapshot waits on
desktop paths. The ordered persistence worker can accept an in-process
editor snapshot immediately and report its durable revision later.

## Acceptance criteria

- Given a blocked local persistence worker, when the desktop submits a
  structural editor snapshot, then admission returns without waiting for
  storage and the catalog remains unpublished.
- Given the worker reaches the submitted revision, then the editor may
  publish that snapshot to the local catalog. A failed write remains
  recoverable and does not publish a catalog snapshot.
- Given a synchronous REST caller, then full workspace replacement still
  reports storage errors before acknowledging success.

## Test scenarios

Use an in-process server with a real worker and a gated store to verify
submission and the durability barrier independently. Existing file and
listener tests exercise synchronous snapshot contracts. Frame and shutdown
regressions are tracked in spec 266.

## Plan

- [x] Observe the missing nonblocking desktop submission.
- [x] Queue full editor snapshots with the existing worker and barrier.
- [x] Publish the catalog only after the confirmed revision.
- [x] Run persistence regressions and the full suite.

The submission test first failed to compile because the desktop had no
ordered nonblocking snapshot entry point. It passed with the writer
paused. The synchronous rollback regression and the full suite passed.
Direct import mutations and catalog selection transitions still use their
existing synchronous entry points.
