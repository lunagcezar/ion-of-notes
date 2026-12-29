# Spec 442 - Localize Account and Notifications settings

## Purpose and evidence

Resolve R9-06. Settings Account and Notifications pages still contain
hardcoded English labels, descriptions, buttons and modal copy instead of
using `ui_text`, producing mixed-language UI.

## Acceptance criteria

- All user-visible copy in the Account and Notifications settings pages uses
  the shared localization helper; technical diagnostics remain parameters.
- English, pt-BR and eo catalogs contain every key; unknown copy falls back to
  English as elsewhere.
- Tests render/check the localized pages in supported locales and verify no
  literal UI copy remains in those modules.

## Test scenarios

- `tests/ui.rs` / `tests/i18n.rs`: Account and Notifications rendering in
  en/pt-BR/eo plus catalog completeness and literal guard.

## Plan

- [x] Route all Account/Notifications strings through `ui_text`.
- [x] Add translations and regression coverage.

## Verification

- Green, `cargo test --locked --no-default-features --test i18n` and `cargo test --locked --features desktop --test ui personal_settings_center_actions_and_space_the_profile_form`.
- Account and Notifications settings copy, status messages, modal text and button labels now pass through `crate::i18n::ui_text`; English, pt-BR and eo catalogs contain all new keys. Tests verify every literal in the two modules is localized or a technical row/control id and that all translations differ from English.
