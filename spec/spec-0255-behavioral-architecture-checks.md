# Spec 255 — Enforce editor policy through behavior

## Purpose and evidence

Review finding R-08 asks for interaction tests alongside inexpensive source
checks. The desktop lock policy must apply to direct widget edits as well
as to dispatched block commands.

## Acceptance criteria

- Given a locked page, when a user clicks and types in its title, then the
  text persists unchanged in the visible editor.
- Given changes to shared widget modules or catalog persistence, then the
  architecture checks cover the shared widget directory and keep catalog
  adapter calls in the application layer.

## Test scenarios

Drive pointer and text input through the desktop frame on a locked page.
Run the architecture integration tests and the existing persistence failure
and session lifecycle tests in the full suite.

## Plan

- [x] Reproduce the title edit through the locked page widget.
- [x] Apply the page lock to the title, add behavioral coverage, and expand
  small source rules to the shared widget directory and catalog boundary.
- [x] Run the full suite.
