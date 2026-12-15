# Spec 215 - Desktop editor and surface corrections

The supplied images show uneven People rows, sparse picker grids, sidebar customization, a heading rail, overflowing databases, page actions, inconsistent menu insets, and selected blocks left empty.

## Acceptance criteria

- Given an identity row or a People form, when it renders, then avatar and text align, inputs use shared field spacing, and menu actions use consistent targets.
- Given a picker or menu, when its width changes, then the content fits the inner width and menu headers share the row label inset.
- Given sidebar customization, when editing a tab, then shortcuts and section definitions are distinct and can be reordered, configured, or moved to another tab.
- Given a page, when scrolling and editing appearance, then its heading rail starts at the title and sticks to the viewport, content stays inside its column, and appearance changes persist on that page.
- Given a cross-block range, when deleting it, then fully selected text blocks disappear while partially selected endpoints preserve their unselected text.

## Plan and tests

1. Cover page appearance defaults and cross-block deletion with integration tests.
2. Reuse shared control and menu surfaces, then update picker and People layout.
3. Extend the sidebar layout and use existing navigation commands.
4. Revise the page outline, column bounds, and action submenus.
5. Run the integration suite and update the UI guidelines and changelog.

## Verification

The desktop integration tests exercise the appearance submenu across two
pages, heading rail placement after a wheel scroll, and cross-block range
deletion. Model tests cover older page records and moving a configured
shortcut to another tab. The full Cargo test suite passed. The changes use
the existing desktop, storage, and transport entry points.
