# Spec 338 - Translate sidebar menu and newly surfaced terms

Audit translation catalogs after the recent UI updates and add missing keys in
English, Brazilian Portuguese and Esperanto for sidebar menu creation actions
and section labels, then route those labels through `ui_text`.

## Acceptance criteria

- Given the sidebar Add shortcut / Add section menus and row settings, when
  the locale is Portuguese (Brazil) or Esperanto, then menu labels use
  translated catalog strings instead of raw English literals.
- Given a new term such as Blank section, Upcoming events, New agent or Rename
  tab, when each locale loads, then the key exists in `en.yml`, `pt-BR.yml` and
  `eo.yml` and resolves to a translated visible label.
- Given English, when the same labels render, then existing English copy is
  unchanged.

## Test scenarios and plan

1. Add an i18n regression test for the new sidebar keys and representative
   translated labels.
2. Add missing keys to all three locale catalogs and replace raw labels in
   `src/ui/dialogs/menus.rs` with `i18n::ui_text` calls.
3. Run i18n, UI/formatting and documentation checks.

## Verification

- Added 20 missing sidebar menu keys to `locales/en.yml`, `locales/pt-BR.yml`
  and `locales/eo.yml`, and routed sidebar menu titles, creation actions,
  section labels, preset classification and row actions through
  `i18n::ui_text`.
- `cargo test --test i18n`, `cargo test --test ui`, `cargo fmt --check` and
  `scripts/powershell/check-docs.ps1` pass.
