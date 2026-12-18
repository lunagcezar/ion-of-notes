# Spec 330 - Restore spellcheck with bundled dictionaries

Restore spelling marks after bundled dictionaries were adopted. A fresh
profile or legacy dictionary preferences must enable the bundled dictionary
matching the interface language, while packaged desktop builds must resolve
dictionaries from the shipped `vendor/dictionaries` directory.

## Acceptance criteria

- Given a fresh or legacy profile, when the app starts in English, Brazilian
  Portuguese or Esperanto, then the matching bundled dictionary is enabled and
  the spell checker is not empty.
- Given preferences where the user disabled every dictionary, when the app
  reloads, then the explicit empty selection is preserved.
- Given a packaged desktop build, when it resolves a bundled dictionary, then
  it checks `vendor/dictionaries` beside the executable as well as the existing
  share and development locations.
- Given the release workflow, when it packages the Windows desktop, then
  `vendor/dictionaries` ships in the archive.

## Test scenarios and plan

1. Add tests for language defaults, one-time legacy migration and explicit
   empty selection preservation.
2. Add the executable-relative vendor dictionary root and wire default
   migration into device preference loading and startup.
3. Run spelling, deployment and UI suites, plus the documentation gate.

## Verification

- `DictionaryPreferences::default_for_language` and one-time migration enable
  the locale's bundled dictionary for `en`, `pt-BR` and `eo` while preserving
  an explicit empty selection.
- Packaged executable lookup now checks `vendor/dictionaries` beside the
  binary and in the share layout; the release workflow ships that directory.
- Spelling, deployment and UI suites pass.
