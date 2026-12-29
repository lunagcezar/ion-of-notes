# spec-171 - Character-anchored comments and block counters

- Status: implemented (2026-11-30)
- Related: `spec-035`, `spec-170`

## Purpose and scope

Comments are anchored to character ranges, not whole blocks. One comment can
cover ranges in more than one block; each touched block shows its own counter
and its own thread listing. The page header actions also work on their labels,
and Add comment opens the inline page-comment field.

## Acceptance criteria

A1. **Given** a text/block selection inside one block, **then** the comment
anchor stores that character range.

A2. **Given** more than one selected block, **when** a comment is sent, **then**
the anchor stores one character range per non-empty selected block and the
comment appears in every touched block's thread.

A3. **Given** a comment spanning blocks A and B, **then** A and B each show a
counter of 1. Two comments touching A show 2 on A.

A4. **Given** a block counter, **when** it is clicked, **then** a floating
comment list opens beside the block with the shared actions/reactions and a
composer; sending refreshes the counter and list.

A5. **Given** Add icon, Add cover or Add comment, **then** both the icon and
the text label are clickable.

A6. **Given** Add comment, **then** the inline page-comment composer below the
title opens (not the discussion panel).

A7. **Given** an existing comment, **then** the same row/action menu is used in
the page composer, the block popup and the discussion side peek.

## Test scenarios

- `tests/ui.rs`: `a_comment_spanning_blocks_counts_once_on_each_block`.
- `tests/comments.rs`: anchor validation (single and multi-range).
- Screenshots: `block-comments`, `page-comment`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `CommentAnchor` keeps the legacy single range and adds `ranges:
  Vec<CommentRange>`. `all_ranges()` returns the legacy range when `ranges` is
  empty, so old JSON remains valid.
- `inline_threads` iterates every range and adds the same comment view to each
  touched block thread, deduplicating repeated ranges in one block.
- `comment_counts` counts a comment once per touched block.
- `render_block` receives the block's count, draws the comment counter and
  publishes its rect; `render_block_comments_popup` reuses `render_comment_rows`.
- Header labels are `Button::new(...).frame(false)`; the icons remain
  `icon_button`.
- `OpenPageComment` renders the page composer below the title; `OpenDiscussion`
  still opens the side peek.

## Plan / tasks

- [x] Add the failing spanning-comment test and this spec.
- [x] Add multi-range anchors and server validation.
- [x] Add per-block counts and the floating thread popup.
- [x] Make header labels clickable and route Add comment to the inline field.
- [x] Update docs, counts and screenshots.
