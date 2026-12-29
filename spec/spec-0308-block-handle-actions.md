# Spec 308 — Block handle actions

The reference shows one block handle with two pointer gestures and a
keyboard shortcut. Use the existing menu styling on the desktop.

Given an editable block, when the user clicks its handle or presses Ctrl+/
with focus in the block, then a menu offers actions for that block. A drag
from the handle continues to reorder blocks. Escape and outside clicks close
the menu. A locked page exposes no block mutations through the handle.

Exercise the focused editor shortcut and menu output through the native
frame harness. Reuse existing block commands and insertion controls.
