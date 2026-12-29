# Spec 248 — Acknowledge desktop saves before closing

## Purpose and evidence

Review findings R-02 and R-03 identify the final viewport close as too late
to finish edits or report a storage error. ADR-018 describes the close
handshake.

## Acceptance criteria

- Given a native close request or application close action with edits in
  flight, when the app handles it, then it keeps the viewport open, freezes
  editor commands and drains the outstanding edits.
- Given a remote save ahead of a newer edit, when the first completion is
  received, then the app recomputes and submits the remaining difference
  before allowing close.
- Given local edits accepted by the worker, when closing, then the app
  waits for a durable acknowledgment. A failed write or deadline keeps the
  workspace available and presents a save error.
- Given a screenshot run, then automated screenshot exit retains its
  disposable behavior.

## Test scenarios

Drive the production eframe app through the viewport input and output
contract with a paused injected store. Verify cancellation of the first
close and permission to close only after release. Persistence integration
tests cover durable failure, deadline and queue semantics.

## Plan

- [x] Observe the viewport contract fail against the old close path.
- [x] Route window close actions through one pre-exit controller.
- [x] Wait asynchronously for local durability and remote completion.
- [x] Run the full suite.
