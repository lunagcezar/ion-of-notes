# Spec 301 — Workspace switcher identity

The reported footer shows a fixed local label while the menu shows the
workspace identity. Both surfaces should use the displayed workspace.

Given a workspace with a custom name and icon, when the desktop renders,
then the footer presents the same name and icon as the switcher menu.
Long names must stay within the footer button.

Verify the production frame with a custom name and icon. This visual-only
change introduces no new persistence or process seam.
