# spec-176 - Per-block comment lists, hover markers and send icon

- Status: implemented (2026-12-01)
- Related: `spec-171`, `spec-173`, `spec-174`

## Purpose and scope

The Notion visual review asked for four corrections: hovering a comment must
highlight its yellow marker in the text, the send control must be an icon, the
comment listing must live in each block's counter popup (not at the bottom of
the page), and a multi-block selection must remain one comment whose quoted
lines are separated by a line break.

## Acceptance criteria

A1. **Given** the pointer is over a comment row, **then** every character range
owned by that comment gets a stronger yellow background and thicker underline;
leaving the row restores the normal marker.

A2. **Given** any comment composer (page field, side peek, block popup or
floating toolbar panel), **then** send is a circular icon button with an upward
arrow; it is muted while the input is empty. No "Send"/"Comment" text button.

A3. **Given** a page with anchored comments, **then** there is no comment
listing at the bottom of the page. Each block's counter opens that block's
thread list with the shared composer; page comments stay under the title and in
the Discussion side peek.

A4. **Given** a selection spanning several blocks, **then** one comment and one
thread are created; the quoted excerpt joins the touched lines with `\n` and
the same thread is reachable from every touched block's counter. The counter
counts the comment once per block.

A5. **Given** a block popup with several discussions, **then** each discussion
renders its own quote bar and comments before the shared composer.

## Test scenarios

- `tests/ui.rs`: `a_comment_spanning_blocks_counts_once_on_each_block`
  (single thread, `block_ids`, newline excerpt, marker comment ids).
- `tests/ui.rs`: `comments_are_listed_per_block_with_a_send_icon`.
- `tests/ui.rs`: `comments_expose_the_full_action_menu`.
- Screenshots: `block-comments`, `page-comment`, `discussion`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `CommentMark { comment_id, start, end }` plus
  `comment_marks_by_block` keep the owner of each character range; the text
  layouter compares the owner with `hovered_comment` and raises the yellow
  alpha/underline.
- `Command::HoverComment` and `ViewState.hovered_comment` carry the hover; the
  list only clears hover that it owns, so the side peek and block popup do not
  fight.
- `send_button` in `ui::icons` draws the circle and up arrow; both composers
  use it.
- `inline_threads` groups by `discussion_id`, accumulates `block_ids`, and
  joins per-range excerpts with `\n`.
- The bottom "Inline comments" section and its block picker are removed; the
  per-block counter popup renders a quote bar for each discussion.

## Plan / tasks

- [x] Add comment-owned marker ranges and hover state.
- [x] Strengthen the hovered marker in the layouter.
- [x] Add the circular send icon to both composers.
- [x] Remove the page-bottom comment listing.
- [x] Join multi-block excerpts into one thread with line breaks.
- [x] Update screenshots, docs and counts.
