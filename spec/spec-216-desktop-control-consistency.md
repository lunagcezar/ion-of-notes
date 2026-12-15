# Spec 216 - Desktop control consistency and motion

The supplied screenshots show tight menus, inconsistent selects and fields, fixed-height pickers, untranslated settings, and colliding version-history scroll areas. Screenshots 1 and 2 are excluded from the request.

- Given a menu, hovering a branch reveals its anchored submenu. Fields, selectors, tabs, and identity rows share their existing desktop control primitives.
- Given a picker tab with little content, the anchored popup fits its contents up to the available height.
- Given Version history, the list and preview have independent scroll state.
- Given a sidebar or side peek change, the pane slides while its contents retain their natural width.
- Given a language change, labels, descriptions, and preference options use the selected desktop catalog. Workspace content and saved identifiers retain their values.

## Plan and tests

1. Exercise the appearance submenu with hover and the real page actions entry point.
2. Migrate menus, selectors, form controls, picker and pane layout.
3. Review locale coverage, update UI guidelines, and run the Rust suite.

## Verification

The appearance regression initially failed because hovering did not expose
the submenu. The desktop suite now exercises hover, popup resizing without
anchor movement, optical profile alignment, and stable side peek layout.
The locale suite checks catalog parity, translated settings copy, and fallback.
The full Cargo suite passed.
