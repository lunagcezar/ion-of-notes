# Spec 343 - Vertically aligned shared checkbox rows

The dictionary list's checkbox and label are not vertically aligned. Add a
shared checkbox control whose box and label share one explicit centerline,
and use it for every labeled checkbox row in the desktop UI (dictionaries,
dictionary picker, people groups, server registration and onboarding).

## Acceptance criteria

- Given a checkbox row, when rendered, then the checkbox box center and the
  label's visible ink center share the same vertical centerline.
- Given a click anywhere on the checkbox label or box, when the control is
  enabled, then the bound boolean toggles and the response reports a change.
- Given the labeled checkbox surfaces, when inspected, then they use the
  shared control instead of raw `ui.checkbox` calls.

## Test scenarios and plan

1. Add a UI test checking the rendered box and label centers, toggling by
   pointer click, and the source use of the shared control.
2. Add `ui::checkbox` in the shared widgets, replace the raw checkbox calls
   and keep existing dictionary and people behavior.
3. Run dictionary/settings/UI suites and documentation checks.

## Verification

- `ui::checkbox` explicitly centers the box and the label's ink bounds on the
  same horizontal centerline and toggles when any part of the row is clicked.
- Dictionary settings, dictionary picker, people groups, server settings and
  onboarding use the shared control; no raw `ui.checkbox` call remains.
- `cargo test --test ui shared_checkbox_centers_box_and_label_and_uses_shared_control`
  passes.
