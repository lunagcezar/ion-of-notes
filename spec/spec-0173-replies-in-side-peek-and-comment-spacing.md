# spec-173 - Replies in the side peek and Notion-like comment spacing

- Status: implemented (2026-11-30)
- Related: `spec-170`, `spec-171`, `spec-172`

## Purpose and scope

The review asked for three things: reply directly inside the discussion side
peek, a hover highlight over the whole "Add icon / Add cover / Add comment"
label (not only its glyph), and comment rows with Notion-like padding and type
size. The same review reported two regressions: the floating selection toolbar
lost its action when clicked, and toggling the sidebar back on could panic on a
negative width. This spec covers those five points and keeps the existing
character-anchored comment data.

## Acceptance criteria

A1. **Given** a discussion is open in the side peek, **then** every comment has
a Reply action and the reply composer is visible above the bottom edge; a sent
reply is stored with `reply_to` pointing at its parent.

A2. **Given** comments and replies, **then** replies render indented directly
below their root comment, in time order, and a reply to a reply still groups
under the same root.

A3. **Given** the pointer hovers "Add icon", "Add cover" or "Add comment",
**then** the whole label row gets the hover background and text color change,
not only the icon.

A4. **Given** a comment row, **then** it uses a 32 px avatar, 14 px author and
body text, 12 px timestamps, framed reaction chips, a separator between
threads, and a bordered composer card with a padded multiline field.

A5. **Given** the floating selection toolbar, **then** a click on one of its
buttons is never treated as a dismissal before the toolbar hit rect exists, so
the Comment panel opens and its Send action creates the comment.

A6. **Given** the sidebar is hidden and shown again, **then** the sidebar panel
renders at `SIDEBAR_WIDTH` and its inner width never goes negative.

A7. **Given** the discussion side peek is open, **then** the same comments are
not also duplicated in the page body below the title.

## Test scenarios

- `tests/ui.rs`: `replies_are_ordered_under_their_parent_comment`.
- `tests/ui.rs`: `the_toolbar_click_is_not_dismissed_before_its_hit_rect_exists`.
- `tests/ui.rs`: `hiding_the_sidebar_skips_its_panel_instead_of_using_a_zero_width`.
- Screenshots: `discussion`, `page-comment`, `block-comments`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `Comment.reply_to: Option<String>` (serde default) and `Comment::reply`.
- `InlineCommentView.reply_to`; `ui::comments::ordered_comments` groups replies
  under their root and is shared by the page body, block popup and side peek.
- `Command::BeginReply` / `Command::CancelReply` and `ViewState.reply_to`; the
  composer shows a "Replying to a comment" chip and clears the target on send.
- One `render_comment_composer` card is parameterized by input/setter/options so
  the page field, side peek and block popup share padding and typography.
- The side peek list scrolls with a bounded height so the composer stays
  reachable; the page body hides its duplicate list while the peek is open.
- `header_action` allocates one clickable rect for glyph and label and paints
  the hover background across it.
- The toolbar outside-click check only dismisses when the stored hit rect is
  known; otherwise the click belongs to the frame that opened the toolbar.
- The sidebar panel has a fixed `SIDEBAR_WIDTH` and the invite card clamps its
  inner width at zero for defence in depth.

## Plan / tasks

- [x] Persist replies and order them under their root.
- [x] Add Reply/Cancel reply state and composer chip.
- [x] Share one composer card across the three surfaces.
- [x] Increase avatar/type/spacing and frame reaction chips.
- [x] Fix the toolbar dismissal timing.
- [x] Guard the sidebar width and re-show path.
- [x] Update screenshots, docs and test counts.
