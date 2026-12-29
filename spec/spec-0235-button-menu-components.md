# Spec 235 - Button and menu components

Shared controls own action and icon button rendering, menu-row labels, and
interaction feedback. Menus and icon buttons provide keyboard focus styling.
Labeled icon controls expose their accessible name and tooltip together.

## Acceptance criteria

- Given a focused or pressed icon control or menu row, then the shared
  control renders the interaction state.
- Given a disabled control, then it uses the muted appearance and does not
  activate.
- Given the workspace dialog close control, then a single shared icon button
  defines its glyph, tooltip, and accessible name.

## Verification

Check ownership of the shared controls and run the desktop interaction suite.

The first test failed because these controls had no shared component module.
