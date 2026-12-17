# Spec 302 — Desktop keyboard navigation

The reported Tab traversal enters the title strip before the sidebar and
visits native window actions. Page rows and tabs also lack individual
focus outlines for their secondary actions.

Given a visible sidebar and document tabs, when Tab traverses the desktop,
then it visits sidebar controls before document tabs and skips the window
controls. Given an expandable page, then the page, disclosure, add and more
actions each receive focus in that order. Secondary actions show a tooltip
when focused or hovered.

Exercise the live frame through keyboard traversal and its accessibility
tree. Use the existing focus stroke and named button conventions.
