# Spec 212 - Desktop navigation and cover alignment

The supplied screenshots show a header whose visible divider extends below its centered controls, oversized breadcrumb menus, Library timestamps crossing the side peek divider, and a page icon separated from its cover.

- Given the visible page bar, when drawn, then controls are centered between its edges.
- Given a breadcrumb menu, when hovering a page with children, then a compact submenu opens from the same row. Clicking the row opens the page. Long names truncate and remain available on hover.
- Given a Library side peek, when both panes render, then each pane clips its contents and column values remain within their cells.
- Given a cover and a page icon, when the page renders, then the transparent, clickable icon is centered on the lower cover edge, with the page actions underneath. Pages without a cover keep the same action order.

Tests cover hover navigation, menu width, the side peek divider, icon placement and action order. No transport or persistence change is needed.

The cover-edge test first reproduced the misplaced icon. The complete suite passed after the layout changes, including pointer-driven breadcrumb, side peek, and cover alignment tests.
