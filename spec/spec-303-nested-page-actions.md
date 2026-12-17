# Spec 303 — Nested page actions

The reported sidebar page menu disappears when the pointer opens Move to.

Given the sidebar page context menu, when the pointer enters Move to and
moves into its destination menu, then both menu surfaces stay open and the
destination remains actionable. Use egui's nested menu state for popups
inside an existing menu.
