# Spec 337 - Hide already-added sidebar sections from Add section

Filter the Add section menu by the active sidebar tab so sections already
present (built-in Favorites, Private, Shared and added custom sections) are no
longer offered again.

## Acceptance criteria

- Given the active tab already contains Favorites, Private, Shared or a named
  section such as Recents, when Add section opens, then those entries are
  omitted from the menu.
- Given a section in another tab, when the active tab menu opens, then that
  section remains available because it is not in the active sidebar.
- Given adding the same section twice, when the layout mutation runs, then no
  duplicate section is appended.

## Test scenarios and plan

1. Add a layout/menu regression test for existing and duplicate sections.
2. Add `SidebarLayout::has_section` and filter the menu entries; guard
   `add_section` against duplicates.
3. Run the UI/model suites and documentation checks.

## Verification

- `SidebarLayout::has_section` checks the active tab by case-insensitive title
  or non-custom source; the Add section menu filters with it and `add_section`
  refuses duplicates.
- The section-picker regression test, formatting and documentation checks
  pass.
