# Spec 390 — Media interaction and session-transition regression tests

## Purpose and evidence

Consolidate the regression evidence requested by the sixth review for the
desktop media path (specs 385-389). The review called for behavioral tests for
slow transfers, duplicate prevention, session replacement, failed staging and
localized viewer feedback rather than only structural source guards.

## Acceptance criteria

- Given a remote video upload blocked in transport, when frames are rendered,
  then the workspace stays interactive, duplicate uploads are refused, and
  closing waits for the video operation.
- Given a remote video upload still in flight, when the desktop session is
  replaced by disconnecting to local storage, then the later completion cannot
  add an upload or status to the new session.
- Given invalid media or a failed player handoff, when staging runs, then no
  partial staging directory remains and no file is retained.
- Given a localized media failure, when each supported locale is selected, then
  the message contains its argument and the technical detail stays intact.

## Test scenarios (written before implementation)

- `tests/remote.rs` — `remote_video_completion_after_session_replacement_is_ignored`.
- `tests/media.rs` — `rejected_or_failed_media_staging_leaves_no_files`.
- `tests/i18n.rs` — `video_media_messages_translate_in_all_locales`.
- Existing `remote_video_transfer_keeps_frames_available_and_close_waits`
  covers slow upload responsiveness, duplicate refusal and close waiting.

## Design

No new production abstraction is needed; these are integration regressions over
the public desktop, staging and localization interfaces introduced by specs
384-389.

## Plan / tasks

- [x] Add the remote session-replacement completion regression.
- [x] Add staging cleanup regressions for rejected media and failed handoff.
- [x] Add localized media message coverage for every locale.
- [x] Run the media, remote, i18n and UI suites and commit the spec.

## Verification

- Green, `cargo test --locked --test media rejected_or_failed_media_staging_leaves_no_files`.
- Green, `cargo test --locked --test i18n video_media_messages_translate_in_all_locales`.
- Green, `cargo test --locked --features desktop --test remote remote_video_completion_after_session_replacement_is_ignored`.
- Runtime equipment limitations: the video dialog was not exercised through a
  native desktop capture or OS player in this session.
