# spec-199 — Floating toolbar for block selections

The fifth user screenshot shows the block toolbar over the sidebar. Given
a selected block range, position its toolbar against the visible selection
inside the document viewport. Prefer above the selection, then below it,
then the visible top of the document for a selection that fills the viewport.
Keep the caret-based placement for inline text selections. Test the viewport
geometry for short and tall selections.
