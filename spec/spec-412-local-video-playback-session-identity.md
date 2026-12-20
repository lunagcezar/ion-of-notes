# Spec 412 — Safe local video playback session identity

## Purpose and evidence

Resolve R7-04. Fresh local desktops use `ui-<uuid>` collaboration session IDs,
while `play_page_video` requires a bare UUID with `expect(...)`, causing a
panic on normal local Play.

## Acceptance criteria

- Collaboration session identity has one format: `Uuid::new_v4().to_string()` in initial construction and every session reset.
- `play_page_video` has no `expect` on the command path; it derives an opaque validated staging namespace or returns a user-visible error.
- A UI regression opens a fresh local app, seeds/records a video upload, triggers Play and verifies a clean worker outcome/hand-off without panic.
- Existing video upload/download/session-transition tests remain green.

## Test scenarios (written before implementation)

- `tests/ui.rs` — fresh local app PlayPageVideo regression (paused/injected opener or staging path).
- `tests/remote.rs` — existing media/session ownership regressions.

## Design

Centralize `new_session_id()` in the UI collaboration state, remove the UUID parse `expect` by giving `MediaStaging` an opaque safe session namespace or deterministic UUID fallback, and add a Play interaction test.

## Plan

- [ ] Unify session ID creation and remove playback expect.
- [ ] Add fresh-session Play regression test.
- [ ] Run UI/media/remote suites.

## Verification

- Green, `cargo test --locked --features desktop --test ui fresh_local_video_playback_does_not_panic_on_session_identity`.
- Session IDs now use one UUID format in initial construction and reset; the
  playback path has no `expect` and reports the missing media failure through
  the localized retry status.
