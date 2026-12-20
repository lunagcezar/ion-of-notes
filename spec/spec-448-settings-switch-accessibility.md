# Spec 448 - Localize Settings switch accessibility labels

## Purpose and evidence

Resolve R10-05. `setting_switch` passed raw English `row.title` to
`WidgetInfo::selected`, so screen-reader labels stayed English in localized
Settings pages. Account/Notifications descriptions were also pre-translated
with `ui_text` before `setting_row` applied `ui_text` again.

## Acceptance criteria

- Notification switches expose the translated row title through accessibility
  metadata in English, pt-BR and Esperanto.
- `setting_row` remains the single translation boundary for its title and
  description source keys; Account/Notifications pass raw source descriptions
  instead of pre-translated strings.
- Non-modal dynamic values (user ID, email address, formatted timestamps) are
  not mistaken for localizable copy.

## Test scenarios

- `tests/visual_matrix.rs`: open Settings in each locale, switch to
  Notifications, and find a Switch accessibility node named with the localized
  desktop-alert title.
- Existing i18n catalog and Account/Notifications layout tests remain green.

## Plan

- [x] Translate the switch accessible title inside `setting_switch`.
- [x] Remove redundant outer `ui_text` calls from Account/Notifications source
  rows.
- [x] Add accessibility-label regression and run desktop/i18n suites.

## Verification

- Red, `cargo test --locked --features desktop --test visual_matrix notification_switches_expose_localized_accessible_labels` saw raw English switch labels in pt-BR (`New comments`, `Desktop attention for comments`).
- Green, the same test passes for en/pt-BR/eo; `cargo test --locked --no-default-features --test i18n` (9 passed) and `cargo test --locked --features desktop --test ui personal_settings_center_actions_and_space_the_profile_form` pass.
- `setting_switch` now translates its accessible `WidgetInfo::selected` label, and Account/Notifications pass raw source keys to `setting_row` for one translation boundary.
