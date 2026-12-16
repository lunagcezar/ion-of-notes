# Spec 266 — Bound close while structural storage is paused

## Purpose and evidence

Review findings R3-05 and the test priorities in the third review call for
a frame-level test of structural writes and the departure deadline.

## Acceptance criteria

- Given a blocked persistence worker, when workspace settings change, then
  the editor returns frames and leaves the catalog unpublished.
- Given a close request while that snapshot is held past the deadline,
  then the viewport stays open and offers the option to keep editing.
- Given storage resumes, then the original structural change is published
  and the editor can close.

## Test scenarios

Use a headless eframe viewport, a real persistence worker blocked by a
channel and a temporary file-backed catalog. Send a settings edit through
the rendered control and advance the frame clock deterministically while
storage remains blocked. Verify a fresh read of the catalog after recovery.

## Plan

- [x] Observe the missing deterministic deadline in the frame test.
- [x] Use the desktop frame clock for the pending departure budget.
- [x] Run the focused structural test and full suite.

Before the change, the frame after the deadline stayed in the saving
state. After switching to the monotonic frame clock, the test observed
recovery before releasing the writer, read the accepted catalog from disk
and closed successfully. The full Cargo suite passed.
