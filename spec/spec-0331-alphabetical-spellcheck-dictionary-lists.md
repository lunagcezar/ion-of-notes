# Spec 331 - Alphabetical spellcheck dictionary lists

Sort the bundled dictionary catalog and custom dictionary entries by display
name in both the preferences picker and the Features > Dictionaries list.

## Acceptance criteria

- Given the bundled dictionary catalog, when it is displayed in the
  spellchecker picker or Dictionaries settings, then entries appear in
  case-insensitive alphabetical order by display name.
- Given custom dictionaries in arbitrary insertion order, when they appear in
  the picker or table, then they also appear alphabetically by name while
  their selection and edit/remove actions still target the correct entry.

## Test scenarios and plan

1. Add a catalog-order regression test.
2. Sort the catalog at load and sort custom entry indices for rendering
   without changing stored selection semantics.
3. Run spelling and UI suites plus documentation checks.

## Verification

- Bundled dictionary display names are sorted case-insensitively; custom
  dictionary indices are sorted before rendering in both the picker and the
  dictionary table while selection/edit/remove indices remain stable.
- Spelling and UI tests plus documentation checks pass.
