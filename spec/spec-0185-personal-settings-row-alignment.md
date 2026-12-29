# spec-185 — Personal settings row alignment

## Evidence and scope

The two screenshots attached to the follow-up show the Delete account button
aligned with the title alone and the profile form touching its avatar. Reuse
the existing option row for the Account, Preferences and Notifications pages.

## Acceptance criteria

- Given a personal setting with a title and description, when the row is
  drawn, then its action is centered vertically against the full text group
  and aligned to the right. This also applies when the description wraps.
- Given the Account profile, when the name and photo controls are displayed,
  then the avatar is centered against the form and the two columns and form
  elements have visible gaps.

## Tests and tasks

- Render the desktop app headlessly through its normal egui entry point.
  Open Account and Notifications through settings navigation and compare the
  bounds of their visible labels and controls at compact and wide widths.
- Update the shared option row and profile layout, then run the desktop
  integration and regression suite.
- No listener or persistence smoke test is needed for this layout change.
