# Spec 333 - Gap between sidebar tab list and preview

Add a consistent horizontal gap between the tab list and the sidebar preview
in Settings > Sidebar so the two columns no longer touch.

## Acceptance criteria

- Given Settings > Sidebar, when the tab list and preview columns render, then
  a named horizontal gap separates them instead of the inherited zero spacing.
- Given inner rows inside either column, when the gap is applied, then their
  existing horizontal spacing remains unchanged.

## Test scenarios and plan

1. Add a layout-constant regression check.
2. Add a named settings column gap token and apply it only between the two
   columns, restoring the inherited inner spacing in each column.
3. Run the sidebar settings/UI tests and documentation checks.

## Verification

- `SETTINGS_SIDEBAR_PREVIEW_GAP` (`SPACE_16`) separates the two columns while
  each column restores the inherited inner horizontal spacing.
- The sidebar gap regression test, formatting and documentation checks pass.
