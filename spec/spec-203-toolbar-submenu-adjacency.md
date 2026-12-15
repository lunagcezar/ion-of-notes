# spec-203 — Keep selection submenus next to the toolbar

The user's screenshots show the More and type menus separated from the
floating toolbar. Given a submenu, align its right edge with the toolbar
and keep a small, fixed vertical gap using the rendered panel height.

- Given enough room below the toolbar, open the panel just below it.
- Given more room above when the panel cannot fit below, open it just above.
- Given limited vertical space on both sides, keep the panel on the side
  with more room and allow scrolling inside it.

Test the rendered gap through the desktop selection toolbar. No listener
or deployment smoke test is needed for this layout change.
