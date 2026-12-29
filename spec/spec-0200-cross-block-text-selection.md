# spec-200 — Character selection across blocks

The user screenshot shows a selection starting partway through a heading and
continuing through the text below. Use the starting and ending caret positions
to select text across blocks, in document order, in either drag direction.

- Given a drag across editable blocks, when the pointer stops inside the last
  block, then the first and last blocks highlight only the selected characters.
  Intermediate text blocks highlight their text.
- Given a whole-block selection, highlight the text line by line using the
  same selection color as the editor. Preserve the structural block actions.
- Given a cross-block text selection, copy, delete, and inline formatting act
  on those character ranges. Delete preserves the blocks and unselected text.
  The block type menu continues to act on the selected blocks.

Test Unicode offsets, both directions, and copying and deleting only the
selected text. Check the paint output and desktop UI suite. No listener smoke
test is needed for the local selection gesture.

The initial range test failed before character endpoints were implemented.
The desktop input regression also reproduced a missed drag when the last
pointer movement and release arrive in a single frame.
