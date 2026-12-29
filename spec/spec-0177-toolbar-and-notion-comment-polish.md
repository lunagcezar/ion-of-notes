# spec-177 - Toolbar reliability and Notion comment polish

- Status: implemented (2026-12-01)
- Related: `spec-157`, `spec-162`, `spec-173`, `spec-176`

## Purpose and scope

Actions on a text selection (style, color, comment) could be lost, while the
same toolbar worked for whole-block selections. Reactions also allowed an
unlimited number of emojis per user, and the comment composer had a full border
and misaligned buttons. This spec fixes the toolbar click path, enforces one
reaction per user per comment, reuses the emoji grid, and aligns the composer
with the Notion reference.

## Acceptance criteria

A1. **Given** a text selection, **when** any toolbar control is clicked,
**then** the toolbar renders before the outside-click decision, its current
rect is returned, and the command is applied. A click outside the toolbar
clears the selection afterwards.

A2. **Given** a mouse-up after selecting text, **then** the selection and its
caret anchor are published even though that frame contains a click.

A3. **Given** a user reacting to a comment, **then** there is at most one
reaction from that user: a different emoji replaces it and the same emoji
removes it.

A4. **Given** the reaction menu, **then** it shows the shared `emoji_grid` with
search, not a fixed five-emoji list.

A5. **Given** any comment composer, **then** it has no outer border; only a
separator below, an avatar aligned with the input, right-aligned icon actions,
and no full-width border around the input.

## Test scenarios

- `tests/ui.rs`: `toolbar_buttons_keep_the_selection_and_report_their_rect`.
- `tests/ui.rs`: `each_user_keeps_at_most_one_reaction_per_comment`.
- `tests/ui.rs`: `comments_are_listed_per_block_with_a_send_icon` (emoji grid,
  frameless input, per-block policy).
- Screenshots: `page-comment`, `block-comments`, `discussion`, `selection-text`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `render_block_toolbar` returns `Option<Rect>` for the toolbar+panel; page.rs
  renders it first, then uses that rect to decide `inside_toolbar` and only
  clears the inline selection on a real outside click.
- `render_block` no longer suppresses selection/anchor capture just because the
  release frame contains a click.
- `toggle_user_reaction` in `ui::comments` replaces or removes the local user's
  single reaction.
- The comment reaction menu searches through the shared `emoji_grid`.
- `render_comment_composer` uses a frameless multiline input, one separator
  below, and icon-only open-discussion/cancel/send actions on the right.

## Plan / tasks

- [x] Return the toolbar rect and render before dismissing.
- [x] Publish selection and anchor on release.
- [x] Enforce one reaction per user per comment.
- [x] Use the shared emoji grid for reactions.
- [x] Remove composer borders and align icons.
- [x] Update tests, screenshots, docs and counts.
