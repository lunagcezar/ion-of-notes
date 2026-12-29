# Spec 385 — Asynchronous desktop media operations

## Purpose and evidence

Resolve sixth-review finding R6-04. The desktop video viewer currently reads
entire files, transfers video and writes playback staging files inside a UI
command. Move that work off the rendering thread and retain the page and
session that initiated it. Use the existing exclusive workspace coordinator
for the in-process server and one independent background job for remote media.

## Acceptance criteria

- Given a selected video or playback request, when I/O is slow, then the
  window continues to repaint, remote navigation remains available and a
  duplicate video operation is prevented.
- Given the current page changes during a remote operation, when upload
  completes, then it belongs to the initiating page.
- Given a new session replaces the initiating one, when work completes, then
  it cannot change the new session or launch a player for the old session.
- Given a transfer is in progress, when the user closes the window, then the
  transition waits for completion or follows the existing departure recovery
  policy. Playback failures leave the controls available for retry.

## Test scenarios

- Hold a real remote video upload at the persistence seam, repaint the
  desktop, reject a duplicate and confirm the close request waits for release.
- Exercise existing local operation and transition tests to verify exclusive
  session ownership. Expanded media interactions are tracked by spec 390.

## Plan

- [x] Observe the regression before implementing the asynchronous entry point.
- [x] Queue upload and playback work with operation identity and progress.
- [x] Verify remote and local transition behavior and document the result.

The native file chooser stays on the platform input path. The typed binary
API, authoritative upload metadata and private media retention are covered by
specs 386–388.

## Verification

- Red, `cargo test --locked --test remote remote_video_transfer_keeps_frames_available_and_close_waits`
  — the app had no path-based entry point for queuing a video upload.
- Green, `cargo test --locked --test remote --test i18n` — 25 passed, including
  the remote upload blocked at persistence, continued frames, duplicate
  rejection and close after acknowledgment.
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 474 core
  tests, 187 desktop tests and Markdown validation passed. The loopback test
  above exercises the actual HTTP adapter used by the desktop.
