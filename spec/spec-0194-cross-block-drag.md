# spec-194 — Drag selection across blocks

The first user screenshot shows a selection spanning several rows of page
content. Given a drag that starts inside editable text and crosses to another
block, the editor selects the contiguous block range in document order,
including skipped rows. Reversing the drag shrinks the range. Releasing fixes
the range for the existing block actions. A drag inside one editor keeps
its character selection. Test the range policy without a listener.
