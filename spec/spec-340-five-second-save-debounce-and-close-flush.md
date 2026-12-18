# Spec 340 - Five-second save debounce and immediate close flush

Increase the quiet period before a desktop edit batch is written from 1 s to
5 s after the last input. Closing the application before that quiet period ends
must still submit the pending edit immediately and wait for the durable save
acknowledgment; existing failed-save recovery stays in place.

## Acceptance criteria

- Given typing stops, when 5 s of quiet elapse, then the pending edit batch is
  written; before 5 s it stays in memory.
- Given continuous typing, when the bounded maximum hold expires, then one
  commit still runs so edits cannot stay unpersisted indefinitely.
- Given pending edits before the quiet period ends, when the window closes,
  then the application immediately forces a save and does not close until the
  write is acknowledged (or a failed-save recovery path appears).
- Given a failed write during the delay, when retried, then the retry keeps
  the existing failure handling and fresh quiet window.

## Test scenarios and plan

1. Update the pure debounce tests and add a UI close-before-debounce test with
   a paused store showing the save is forced immediately and acknowledged.
2. Raise `TYPING_DEBOUNCE_SECS` to 5 s and update the structural-save wait.
3. Update requirements/spec notes and run UI, persistence and documentation
   checks.

## Verification

- `TYPING_DEBOUNCE_SECS` is 5.0 with the existing bounded hold; `PendingEdits`
  waits 5 s of quiet and closing before that period forces a snapshot save and
  waits for acknowledgment. Failed-save recovery remains unchanged.
- `cargo test --test ui typing_debounce` (2 tests),
  `close_flushes_pending_typing_before_the_debounce_elapses` and
  `structural_save_keeps_frames_responsive_and_close_has_a_deadline` pass.
