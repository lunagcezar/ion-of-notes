# Spec 251 — Load the member directory asynchronously

## Purpose and evidence

Review finding R-05 identifies synchronous directory requests while opening
search, sharing, Settings People or Library on a remote session.

## Acceptance criteria

- Given a slow remote member request, when opening a surface that uses the
  directory, then its frame completes using the cached member list.
- Given overlapping refresh requests, then at most one member fetch is
  outstanding. A successful reply updates the roster and Library owner.
- Given a Share page request, when the user navigates elsewhere before the
  reply, then the old page cannot replace the new page's permission display.
- Given a failed member request, then the last successfully loaded roster
  remains available.

## Test scenarios

Hold the real loopback member endpoint in middleware and drive a search
shortcut through the desktop frame. Confirm the frame returns before the
endpoint releases the reply. The worker is the existing transport seam.

## Plan

- [x] Reproduce the blocked search frame.
- [x] Route remote member and page-share reads through the worker.
- [x] Preserve cached data and scope share results to the current page.
- [x] Run the full suite.
