# Spec 210 - Desktop page navigation and Library controls

The supplied screenshots show centered page actions, breadcrumb navigation with nested menus and an initial five-row limit, and a Library with meaningful icons, expandable rows and linked parents. Use the desktop app palette and native menu components.

- Given a page header, when it is drawn, then its breadcrumb chips and actions are centered with readable padding and separators.
- Given a breadcrumb menu, when it opens, then the user can navigate the current level and descend through child menus. Each level initially displays up to five pages, with an action to reveal the rest.
- Given a Library tab, when a visible parent is expanded, then matching children appear indented, and the source cell links to the parent page. Filtered descendants whose parent is absent remain accessible.
- Given tabs in Library, settings, or an asset picker, when rendered, then they share padded targets and can optionally show a glyph.

Tests: verify the filtered outline, alignment and button metrics with desktop integration tests. Implement the shared button, the page menu, and the Library outline. No listener or new persistence seam is required.

The outline test initially failed to compile because the projection did not exist. The final suite exercised disclosure, source navigation, breadcrumb expansion and header alignment.
