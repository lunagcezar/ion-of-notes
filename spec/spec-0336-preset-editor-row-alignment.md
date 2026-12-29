# Spec 336 - Preset editor row alignment

Place the new-preset name and classification dropdown side by side and use the
shared button-group row so the icon button, name field and dropdown share one
height and vertical alignment.

## Acceptance criteria

- Given a new sidebar preset draft, when its editor renders, then the name
  field and Optional/Default classification are on one aligned row.
- Given the preset icon picker, when it renders beside the name field, then it
  uses the same button-group height and vertical alignment as the adjacent
  controls.
- Given an existing saved preset, when its editor renders, then the name field
  uses the remaining row width without a classification control.

## Test scenarios and plan

1. Extend the sidebar preset editor regression to assert the name and
   classification share a row and that the layout constant/component are used.
2. Add the classification width token, make it optional for
   `preset_classification`, and wrap icon/name/classification in
   `button_group_row`.
3. Run the sidebar/UI tests, formatting and documentation checks.

## Verification

- New preset drafts render the icon picker, name field and Optional/Default
  dropdown in one aligned `button_group_row` with shared 30 px height; existing
  presets use the full row width for the name.
- `button_group_row`/`button_group_column` now use content-sized
  horizontal/vertical layout so following controls are not pushed down.
- The preset editor row test, sidebar preset flow, formatting and documentation
  checks pass.
