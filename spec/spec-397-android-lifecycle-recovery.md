# Spec 397 — Android lifecycle and persistence recovery

## Purpose and evidence

The sixth review (§9.2) requires background/foreground persistence evidence and
recovery after process termination rather than only build verification. The
Android target uses the shared local JSON profile under the app data directory,
so lifecycle flushes and reopen behavior can be tested through the public
desktop session boundary without an emulator.

## Acceptance criteria

- Given pending edits and a Background or Terminate lifecycle event, when the
  shared lifecycle policy runs, then it requires a flush on both desktop and
  Android; Foreground and clean profiles require no flush.
- Given an Android-shaped profile path under a prepared app data directory,
  when a page is created and persistence is flushed, then reopening the session
  recovers the page from durable files.
- Given a corrupt durable workspace document, when Android reopens the profile,
  then it opens a temporary read-only fallback, preserves the original bytes
  and does not overwrite the document.
- The data directory preparation rejects files/symlinks and keeps the profile
  layout under `ion-of-notes/`.

## Test scenarios (written before implementation)

- `tests/android.rs` — `android_lifecycle_policy_requires_flush_before_background_or_termination`,
  `android_profile_recovers_after_session_reopen`,
  `android_profile_preserves_a_corrupt_durable_document_on_reopen`,
  `application_data_directory_is_prepared_and_validated`.

## Design

Add lifecycle event/action classification and profile path/directory helpers
in `src/app/platform.rs`; use the existing `DesktopSession` persistence queue
and recovery fallback. Native Android pause/resume wiring and device emulator
execution remain runtime verification pending a system image.

## Plan / tasks

- [x] Add lifecycle policy classification and profile recovery regressions.
- [x] Run the Android suite and document pending runtime checks.
- [x] Update readiness docs and commit the spec.

## Verification

- Green, `cargo test --locked --no-default-features --test android` — 6 passed.
- Limitation: pause/resume and process-kill recovery on an actual Android
  emulator/device were not executed because no system image is installed; the
  shared persistence/recovery policy is covered through the public session API.
