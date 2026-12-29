# Spec 315 — Block action menu

Given an editable block, when the user opens its actions from the gutter
or keyboard, then show a searchable menu with block type, text color, and
background color options. Search includes choices from the submenus.
Opening the menu highlights the entire content row. The handle must remain
interactive during a drag, including on an empty paragraph. Empty blocks
can also be deleted from the menu.

Verify menu interaction and filtering in the native frame harness and
exercise foreground/background round-trip through the block contract.
