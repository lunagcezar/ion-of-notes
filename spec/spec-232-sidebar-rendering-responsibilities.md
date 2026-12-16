# Spec 232 - Sidebar rendering responsibilities

The sidebar entry point composes its layout. Shortcut behavior, customization,
drag targets, tabs, the page tree, and the bottom account controls live in
their respective modules. Existing sidebar callers keep one facade.

## Acceptance criteria

- Given a sidebar interaction, when the desktop renders regular or customize
  mode, then navigation, drag selection, and page controls behave as before.
- Given a change to a sidebar responsibility, then the owning module can be
  edited without changing the root layout implementation.

## Verification

Check the sidebar module boundaries and run the existing desktop sidebar,
shortcut, and page navigation integration tests.

The architecture test initially failed because the sidebar facade still
defined drag target selection and page-row rendering.
