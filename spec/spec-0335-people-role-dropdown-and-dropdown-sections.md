# Spec 335 - People role dropdown and reusable dropdown sections

Use the application dropdown/menu style for the People role selector and add a
shared section helper with a muted caption and a trailing separator when more
sections follow.

## Acceptance criteria

- Given the People role menu, when opened from a member row, then its trigger
  and options use the same dropdown/menu component and spacing as Preferences
  selectors; guest actions use the same menu rows.
- Given a dropdown section, when a following section exists, then the helper
  renders a muted caption and a separator at the bottom of the section.
- Given the People dropdown, when the role changes, then the same People
  SetRole command is dispatched; selecting the current role does nothing.

## Test scenarios and plan

1. Add a regression check for the shared dropdown section helper and People
   menu usage.
2. Add `select_section`, route non-guest member role menus through
   `select_popup`/`select_option` and guest actions through `menu_popup` rows.
3. Run formatting, People/UI tests and documentation checks.

## Verification

- `select_section` renders an optional muted caption and adds spacing plus a
  bottom separator when another section follows; the People role menu uses
  `select_popup`/`select_option` and guest actions use `menu_popup` rows.
- The dropdown regression test and formatting pass; documentation checks
  cover the updated UI guideline.
