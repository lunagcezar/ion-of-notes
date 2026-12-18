# Spec 334 - Dirty-gated sidebar preset actions and button groups

Show Save changes and Cancel in the sidebar preset editor only after the draft
has a real modification. Standardize multi-button rows and columns with a
shared group component that fixes their gap and button height.

## Acceptance criteria

- Given an untouched new or existing preset draft, when the editor renders,
  then Save changes and Cancel are hidden.
- Given a changed title, icon, classification, tab, section or shortcut, when
  the editor renders, then the action buttons appear; discarding returns to the
  hidden state.
- Given a button row or column built with the shared group component, when
  mixed primary/small buttons render together, then every button has the same
  height and the shared group gap.

## Test scenarios and plan

1. Add tests for dirty detection and button-group constants/components.
2. Add `SidebarPreset::is_dirty`, gate the action row for owner dirty drafts
   and wrap Save changes/Cancel in `button_group_row`.
3. Run formatting, UI/model tests and documentation checks.

## Verification

- New preset drafts are clean until modified; existing drafts compare against
  the saved preset; Save changes/Cancel render only while dirty.
- `button_group_row` and `button_group_column` share the named gap and pin
  compact/primary buttons to the group height; the sidebar editor and gallery
  consume them.
- The dirty/button-group regression test and formatting pass.
