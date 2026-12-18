# Spec 320 — Empty blocks in a drag selection

Given a mouse drag across multiple blocks, when the selection covers empty rows, then show those rows as selected. Backspace removes covered empty rows together with the other selected content. A click or caret within a single empty row keeps ordinary text editing behavior.

Drive a press, drag, release and Backspace across three empty blocks in the desktop frame. Confirm the following paragraph survives and the covered placeholders disappear.
