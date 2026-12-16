# Spec 265 — Give pending saves one departure coordinator

## Purpose and evidence

Review milestone B calls for one coordinator for closing the desktop and
changing connections. The previous close state and optional connection
intent could disagree when a window close arrived during a connection
change. Ordinary edit submission also relied on the timing of undo capture.

## Acceptance criteria

- Given a connection change is waiting for the departing profile to save,
  when the user closes the window, then the same drain finishes and closes
  without installing the pending connection.
- Given edits arrive while undo capture is coalescing, when the debounce
  elapses, then autosave submits those edits.
- Given a save error blocks departure, then the active workspace remains
  available for recovery.

## Test scenarios

Hold an actual local write while preparing a server connection, request a
viewport close and release the write. Exercise autosave after a title edit
following a click without forcing a reload. The real worker and headless
viewport are the integration seams.

## Plan

- [x] Observe the ignored close and missed autosave.
- [x] Make one departure state own both intent and progress.
- [x] Schedule edit submission independently of undo capture.
- [x] Verify the focused regressions and run the full suite.

The held-write regression first showed that a pending remote connection
was installed despite the viewport close. The autosave regression also
confirmed a short edit remained unsaved without forcing a reload. Both
pass with intent-owned transition state and independent autosave
scheduling. The full Cargo suite passed.
