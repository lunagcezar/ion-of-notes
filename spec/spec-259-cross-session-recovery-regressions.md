# Spec 259 — Verify recovery across desktop session boundaries

## Purpose and evidence

The second review calls for integration coverage of the last edit during
close, failed local persistence, interrupted workspace switching, and late
results from a replaced session. The earlier specifications establish the
mechanisms and individual regression tests.

## Acceptance criteria

- Given a held remote editor write and a second local edit, when the user
  requests close, then the window waits for both saves and reopening the
  server page returns the second edit.
- Given a failed local write, when the user requests close, then the error
  remains visible, the editor retains the edit, and retry can recover it.
- Given a previously interrupted workspace switch or superseded connection,
  then the existing end-to-end replay tests still protect the active session.

## Test scenarios

Use a real loopback server with a gated collaboration or page write, and
drive the production desktop through text and viewport events. Read the
page through a fresh REST client after the app allows close. The local
failure test uses the same application frame and a deterministic failing
store. The process restart test remains in the persistence suite.

## Plan

- [x] Complete the delayed remote close and failed local close regressions.
- [x] Fix any uncovered save coordination issue.
- [x] Run the full suite and record the review response.
