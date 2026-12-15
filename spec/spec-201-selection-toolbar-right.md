# spec-201 — Right-align the floating selection toolbar

Given an inline or block selection with room beside the document, place its
toolbar in the right gutter. With less room, align it to the document's right
edge and prefer a position below the selection. Keep the toolbar inside the
viewport when the selection reaches a screen edge. Test the layout with a
wide gutter, a narrow gutter, and a selection taller than the viewport.

Panels opened from the toolbar use the same right-aligned placement so an
expanded type menu does not jump left into the document. Test the position
through the desktop type button after a cross-block selection.
