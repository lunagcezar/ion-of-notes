# Spec 278 — Show delayed workspace operations without releasing storage

## Purpose and evidence

Review finding R4-02 identified that the `Working` phase of a workspace
operation had no elapsed-time state. A close request while the worker was
held only set a flag, leaving the user without progress context or effective
recovery controls.

## Acceptance criteria

- Given a workspace operation that runs beyond the delay threshold, then the
  view still renders, identifies the operation, shows elapsed time and offers
  to keep waiting, export a recovery copy or close after the operation.
- Given a delayed operation, then it is not treated as a failed write and the
  exclusive storage handles remain with the worker.
- Given a close request during a delayed operation, then the window waits for
  the acknowledged result before closing and can still export the visible
  draft.

## Test scenarios

Hold the import workspace write, advance the desktop frame clock past the
delay threshold and verify the delayed view, controls and deferred close in
`tests/ui.rs`. After releasing storage, verify the import completes and the
window closes with the imported page in the catalog.

## Plan

- [x] Observe the missing delayed state and close progression.
- [x] Track operation start time and derive an explicit progress state.
- [x] Add delayed-operation progress, elapsed time, export and close actions.
- [x] Run the focused regression and full suite.

The delayed-operation regression first failed to compile because the working
phase had no progress state. With the elapsed-time view, the held operation
rendered its controls, deferred close until acknowledgment and published the
import. The default Cargo suite passed.
