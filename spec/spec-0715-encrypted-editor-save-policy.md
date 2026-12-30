# Spec 0715 — Encrypted editor save policy

## Purpose and evidence

R22-09 found that the desktop and accessibility surfaces enable normal
saving during a conflict and that save commands can ignore catalog state.

## Acceptance criteria

- Given an unresolved encrypted draft conflict, when requesting ordinary
  save by pointer or accessibility, then the save action is unavailable and
  the compared versions and remote revision remain intact.
- Given an unavailable or read-only catalog entry with a draft, when trying
  to flush changes, then the draft stays available without issuing a write.
- Given a recoverable transport error for a writable current entry, when
  requesting a manual retry, then the ordinary save may try again.

## Test scenarios and plan

1. Extend the remote desktop conflict regression to examine the accessibility
   action and try the pointer action before explicitly resolving the draft.
2. Share the save check between command dispatch and both render paths.
3. Keep conflict on the affected entry across catalog refreshes. Verify the
   existing close, reload and save-as-new journeys over the real listener.

## Verification

The remote regression initially failed on an enabled accessibility Save
button during conflict. It passed after the save policy was shared.
The complete workspace suite found an accessibility fixture that switched
pages while a draft was pending. The updated fixture verifies the disabled
page action and saves the draft before switching. The focused accessibility
and documentation targets passed after that change. The rest of the workspace
suite passed. Formatting and Clippy passed in both feature profiles, with the
existing server-only `url` manifest warning.
