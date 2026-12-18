# Spec 339 - Keep spelling marks visible inside the text clip

Spelling detection and suggestions work, but the underline is painted on the
bottom edge of the text row, which coincides with the text clip rect bottom and
is clipped away in real blocks. Paint each mark slightly above the row bottom
so every misspelled word remains visibly marked.

## Acceptance criteria

- Given a multiline prose editor without a frame, when the text contains
  unknown words, then every misspelled range paints a visible underline
  strictly inside the text clip rect.
- Given a correctly spelled word, when the text is checked, then no mark is
  painted for it.
- Given the spelling suggestion context menu, when it opens, then it still
  uses the same error ranges and applies the chosen replacement.

## Test scenarios and plan

1. Add a UI regression test running `mark_and_suggest` on a frameless multiline
   `TextEdit` and asserting each red mark lies inside the text clip.
2. Offset the underline inside the row bounds instead of on the clip edge.
3. Run spelling, UI and documentation checks.

## Verification

- `mark_and_suggest` draws each underline one logical pixel above the row
  bottom, strictly inside the text clip rect.
- `cargo test --test ui spelling_marks` (2 tests) and
  `cargo test --test spelling` (8 tests) pass.
