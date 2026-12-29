# spec-178 - Shared emoji filter, aligned comment chrome and mention menu

- Status: implemented (2026-12-01)
- Related: `spec-173`, `spec-176`, `spec-177`

## Purpose and scope

The Notion review found that the reaction picker duplicated the page-icon
filter, the comment counter sat inside the text column, hover/click on marked
text did not open a thread, avatars and inputs were misaligned, the side peek
had no inner padding, the composer lacked attach/mention actions, and comment
buttons were text glyphs with tiny hit areas. This spec consolidates those
pieces into shared components and Notion-like layout.

## Acceptance criteria

A1. **Given** the page-icon picker and the comment reaction menu, **then** both
use the same `emoji_picker::filter_field` and `emoji_grid`; there is no second
search field implementation.

A2. **Given** a block with comments, **then** its counter is placed after the
text column and aligned with the block row, not over the text.

A3. **Given** the pointer is over a comment row, **then** every character range
owned by that comment gets the stronger yellow marker.

A4. **Given** a click on commented text, **then** the block comment list opens
for that block.

A5. **Given** a comment row or composer, **then** avatars align vertically with
the author/input row, and the composer uses generous inner spacing.

A6. **Given** the Discussion side peek, **then** it has internal padding and a
content background matching the page.

A7. **Given** a comment composer, **then** it offers attach, mention and send
icons; the mention menu searches members and pages and inserts a person, page
or date mention. Send is a filled accent circle.

A8. **Given** comment row actions, **then** they are Material icons (emoji and
more) with 28 px targets, not text glyphs.

## Test scenarios

- `tests/ui.rs`: `picker_filter_field_fills_and_centers_its_container`
  (shared filter component).
- `tests/ui.rs`: `comments_are_listed_per_block_with_a_send_icon`
  (shared filter, mention popup, attach/mention icons, counter offset, marked
  text opening the thread, side-peek padding).
- `tests/ui.rs`: `each_user_keeps_at_most_one_reaction_per_comment`.
- Screenshots: `page-comment`, `discussion`, `block-comments`, `iconpicker`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `emoji_picker::filter_field` owns the rounded, frameless search field; the
  page-icon picker and the reaction menu both call it.
- The block counter uses `row_rect.right() + SPACE_8` clamped to the visible
  area, so it sits after the text column.
- `render_comment_row` returns whether `ui.interact` says the row is hovered;
  `render_comment_rows` publishes one `HoverComment` change per list.
- A click on a character covered by `CommentMark` pushes
  `OpenBlockComments`.
- `CommentComposer` gained `show_attachment`, `show_mentions` and `pages`;
  attach toggles the existing attachment path field, mention opens
  `egui::Popup::menu` with a search field, members, pages and Today.
- Row actions use `icon_button` with `draw_emoji`/`draw_ellipsis`; send uses
  the accent `send_button`.
- The Discussion panel uses an explicit `palette.content` frame with
  `SPACE_16`/`SPACE_8` inner margins.

## Plan / tasks

- [x] Extract the shared emoji filter field.
- [x] Move the counter after the content column.
- [x] Publish row hover and open threads on marked-text clicks.
- [x] Center avatars/inputs and pad the side peek.
- [x] Add attach/mention/send icons and the mention menu.
- [x] Replace row text glyphs with Material icon buttons.
- [x] Update tests, screenshots and docs.
