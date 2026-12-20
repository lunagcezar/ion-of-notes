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

- [ ] Route all Account/Notifications strings through `ui_text`.
- [ ] Add translations and regression coverage.
