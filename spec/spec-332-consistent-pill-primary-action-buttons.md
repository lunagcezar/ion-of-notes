# Spec 332 - Consistent pill primary action buttons

Standardize primary action buttons on one pill-shaped shared component so
settings surfaces no longer mix `Primary` rounded-rectangle and `PrimaryPill`
styles (for example Add members versus New tab).

## Acceptance criteria

- Given any primary action button, when rendered through the shared button
  component, then it uses the pill radius and accent fill consistently.
- Given the settings pages and standard primary-button helper, when they render
  actions such as Add members, New tab or dialog confirmations, then they use
  the same pill geometry.
- Given the component source, when checked, then no separate `PrimaryPill`
  variant or rectangular primary-button helper remains.

## Test scenarios and plan

1. Add a regression check for the single primary pill style and helper radius.
2. Make `ButtonStyle::Primary` use the pill radius, remove the duplicate
   `PrimaryPill` variant and update its callers; align `primary_button_auto`.
3. Run formatting, Clippy, UI/settings tests and documentation checks.

## Verification

- `ButtonStyle::Primary` and `primary_button_auto` both render full pill
  radius; the duplicate `PrimaryPill` variant is gone and all settings callers
  use the shared primary style.
- The primary pill regression test passes; formatting and documentation checks
  pass.
