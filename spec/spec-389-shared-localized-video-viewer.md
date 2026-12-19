# Spec 389 — Shared and localized video viewer

## Purpose and evidence

Resolve sixth-review finding R6-09. The video viewer clones every visible
`FileUpload` and its filename on each frame, repeats the centered window and
list card styling, and formats several media failures directly in English.

## Acceptance criteria

- Given uploads on several pages, when the viewer redraws, then it iterates
  borrowed rows for the selected page and retains the existing empty state and
  action behavior. Only a selected video ID is copied into an action.
- Given a video or template window, when it renders, then its centered window
  layout and list card use the same components while retaining their existing
  metrics and framing.
- Given a file read, transfer, staging or player failure, when the desktop
  presents it, then the explanation is localized and retains diagnostic detail.

## Test scenarios

- Guard the video view's borrowed list and shared component use.
- Verify localized media messages and arguments in each supported locale.
- Run the UI, fidelity, screenshot and transition regression suites.

## Plan

- [x] Observe the viewer and locale regressions.
- [x] Reuse the existing surface layer, borrow rows and localize feedback.
- [x] Verify the viewer and document any runtime checks still pending.

## Verification

- Red, `cargo test --locked --test ui video_viewer_` — the video and template
  windows had no shared centered dialog component.
- Red, `cargo test --locked --test i18n video_viewer_` — the localized file read
  error fell back to an untranslated key.
- Green, `cargo test --locked --test ui --test i18n video_viewer_` — both passed.
- Green, `cargo fmt --check` and
  `cargo test --locked --test ui --test fidelity --test screenshot video_viewer_`.
- Runtime checks still pending: the native desktop dialog was not exercised
  through a real native screenshot capture in this session; the interaction
  coverage relies on the UI regression suite and shared metrics.
