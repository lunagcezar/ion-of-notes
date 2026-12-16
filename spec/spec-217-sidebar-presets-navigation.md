# Spec 217 - Sidebar presets and desktop navigation

The supplied images show sidebar tabs and presets, title-bar alignment, and
anchored sidebar menus. The written request also specifies breadcrumb exit,
auxiliary mouse navigation, block-menu dismissal, and the favorite marker.

- Given a preset catalog, new personal layouts copy default presets, optional presets can be added manually, and personal edits leave the published source intact.
- Given the Sidebar settings editor, an owner can create and edit workspace presets with the same shortcut and section controls used for personal tabs.
- Given a tab strip, Home uses a fixed Material icon, new tabs use a dotted icon, and Alt plus a digit selects the corresponding tab.
- Given menus and navigation, breadcrumb branches close after a pointer-exit delay, sidebar menus attach to their triggers, and block menus close on outside clicks.
- Given title-bar controls and favorites, controls share a vertical center and the favorite state uses a filled amber star.

Tests cover preset copying, serialization, number shortcuts, and navigation. Reuse existing desktop input, sidebar editor, and workspace settings transports.

The initial integration test failed to compile before `SidebarPreset` and
`SidebarLayout::with_presets` were implemented. Desktop render tests exercise
title-bar alignment, a breadcrumb branch across pointer exit, auxiliary mouse
history, and the expanded and collapsed sidebar tab states. The changes reuse
the existing desktop input and workspace settings transports. They require no
new listener or deployment smoke test.
