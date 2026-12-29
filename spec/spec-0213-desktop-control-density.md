# Spec 213 - Desktop control density and hover targets

The supplied images show quiet page-header actions with a more generous compact hit target, undersized database and People buttons, a tight emoji popover, and editor gutter controls that should follow the first text line.

- Given a page header, hovering its region reveals compact actions with icon and label aligned. The title keeps its position when the actions appear.
- Given a breadcrumb, hovering opens its menu and clicking a page breadcrumb navigates to that page. Submenus can still be traversed by hover.
- Given a wrapped paragraph or heading, the gutter handles align with the first laid-out line.
- Given a database view or People settings, their actions use shared button sizes and states.
- Given the workspace emoji picker, its content has an inset on all sides and the filter spans the grid width with its own text inset.

Exercise hover and stable position in desktop frames, check the existing picker geometry and use wrapped headings to verify gutter alignment. Update the UI guidelines for the shared patterns. This spec covers desktop presentation and the layout guidelines.

The header test initially reproduced always-visible controls. The completed suite verifies hover behavior, stable title placement and first-line gutter alignment in desktop frames.
