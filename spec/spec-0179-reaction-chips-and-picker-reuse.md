# spec-179 - Reaction chips, shared picker and comment layout polish

- Status: implemented (2026-12-01)
- Related: `spec-177`, `spec-178`

## Purpose and scope

The Notion review asked for larger reaction emojis with counts and an accent
state for the current user, reuse of the complete emoji picker (filter, grid,
categories and footer), vertical alignment of avatars/actions/composers, real
tooltips and a system attachment dialog, more side-peek padding, aligned
subpage lists and a gap between header actions and the page icon.

## Acceptance criteria

A1. **Given** comment reactions, **then** equal emojis are aggregated into one
chip showing the emoji at 20 px plus its count. A reaction from the current
user uses the accent fill; clicking the chip toggles that reaction.

A2. **Given** the reaction picker, **then** it uses the same component as the
page-icon picker: shared filter field with clear control, categorized grid,
Recent/Custom handling and the category footer.

A3. **Given** a comment, **then** the avatar is vertically centered with the
author/time/actions row, the reaction chips and action buttons are vertically
centered, and the text/reactions/reply stack is indented under the author.

A4. **Given** a comment composer, **then** the avatar and single-line input are
vertically centered; send, attach, mention, open-discussion and cancel are
icon-only controls with tooltips; send is the filled accent circle.

A5. **Given** the attach control, **then** it opens the system file dialog and
the selected file appears as an attachment chip; page comments store the path
and render it under the comment.

A6. **Given** the Discussion side peek, **then** it uses 24 px horizontal and
16 px vertical inner padding.

A7. **Given** a subpage list, **then** its rows align with the block text
column and the trailing "Add a page" row.

A8. **Given** the page header, **then** there is an 8 px gap between the
Add icon/cover/comment group and the page icon/title.

## Test scenarios

- `tests/ui.rs`: `comments_are_listed_per_block_with_a_send_icon` (shared
  picker, category footer, reaction chip, attach/mention, layout policy).
- `tests/ui.rs`: `picker_filter_field_fills_and_centers_its_container`.
- `tests/ui.rs`: `each_user_keeps_at_most_one_reaction_per_comment`.
- Screenshots: `discussion`, `page-comment`, `subpages`, `iconpicker`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- Reaction chips aggregate by emoji, use `SPACE_20` glyphs, a 28 px pill and
  `palette.accent` when the local user reacted.
- `emoji_picker::picker_content` owns filter + grid + category footer;
  `page_icon` and the reaction popup both call it. `filter_field` includes the
  clear control.
- Comment rows use a 32 px header row (`allocate_ui_with_layout`) so avatar,
  author and action icons share one center line; body content follows below.
- The composer uses a single-row frameless input and a fixed 32 px icon row.
- `Command::PickCommentAttachment` opens `image_asset::pick_file` and stores the
  path; `Comment.attachments` persists page-comment attachments.
- Subpage rows indent by the block control width; the header adds `SPACE_8`.

## Plan / tasks

- [x] Aggregate reaction chips with count and accent.
- [x] Reuse the full emoji picker in reactions.
- [x] Align comment header, reactions and composer.
- [x] Add tooltips and the attachment dialog.
- [x] Pad the side peek, align subpage lists and add the header gap.
- [x] Update tests, screenshots and docs.
