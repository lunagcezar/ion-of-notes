# Spec 313 — Native image drops

Given an editable full-page document and an image drop from the operating
system, when the platform supplies no pointer position, then append the
image to that document. With a position in the editor, keep the existing
row-relative insertion. Drops over other surfaces remain scoped to those
surfaces.

Exercise both event shapes through the production desktop frame and verify
that the resulting image block is persisted.
