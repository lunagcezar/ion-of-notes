# spec-181 - Inline comment focus and picker container parity

- Status: implemented (2026-12-01)
- Related: `spec-176`, `spec-178`, `spec-180`

## Purpose and scope

The review found that the comment counter still lived inside the text area,
picker tabs used different container heights, the counter icon and number
collided, block reaction chips were not aligned like comment chips, the mention
menu closed when focusing its search box, the extra cancel control was
unnecessary, and clicking a highlighted range showed every thread in the block
instead of only that range's thread.

## Acceptance criteria

A1. **Given** a block with comments, **then** the counter sits after the text
column with a visible gap; its icon and number are separate with a small gap.

A2. **Given** the page-icon dialog, **then** Emoji, Icons and Upload share the
same tab row, filter row position, grid height and dialog height; upload uses
the shared filter field for its source.

A3. **Given** a block reaction, **then** it uses the same ink-centered chip as
comment reactions, with count and accent state.

A4. **Given** the mention menu, **then** clicking its search box keeps the menu
open; only an outside click closes it.

A5. **Given** a page comment composer, **then** there is no cancel button.

A6. **Given** a highlighted comment range, **then** hovering the range
highlights it and clicking it opens only that range's thread, not all block
threads. Hovering rows in the comment window does not highlight the text.

A7. **Given** the comment composer, **then** send stays inside the separator
edge.

## Test scenarios

- `tests/ui.rs`: `comments_are_listed_per_block_with_a_send_icon`.
- `tests/ui.rs`: `picker_filter_field_fills_and_centers_its_container`.
- `tests/ui.rs`: `iso_timestamps_are_shown_in_local_time`.
- `tests/ui.rs`: `each_user_keeps_at_most_one_reaction_per_comment`.
- Screenshots: `iconpicker-emoji`, `iconpicker-icons`, `block-comments`,
  `page-comment`, `discussion`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- The block counter is a 40 px pill at `row_rect.right() + 32`, with the note
  glyph at the left and the number right-aligned.
- `PICKER_GRID_HEIGHT` and a closing `allocate_space` keep every dialog tab the
  same height; both tabs render the filter at the same y.
- `icon_picker` owns icon grid and upload; upload uses `filter_field` for the
  source.
- `widgets::reaction_chip` is the single reaction pill used by comments and
  blocks.
- The mention popup uses `PopupCloseBehavior::CloseOnClickOutside`.
- `OpenBlockCommentsAt(block, comment)` stores `open_comment_focus`; the popup
  filters threads by that comment id. Marker hover lives in the block editor
  and pushes `HoverComment`.
- Comment rows no longer publish hover state; cancel was removed from the
  composer options.

## Plan / tasks

- [x] Move the counter outside the text and separate icon/number.
- [x] Standardize picker tab containers and heights.
- [x] Share the reaction chip with block reactions.
- [x] Keep the mention popup open on its search box.
- [x] Remove the composer cancel control.
- [x] Focus the thread by marker range; hover only on marked text.
- [x] Update tests, screenshots and docs.
