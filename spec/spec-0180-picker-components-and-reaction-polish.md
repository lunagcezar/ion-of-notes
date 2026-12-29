# spec-180 - Picker components, implicit add-block and reaction polish

- Status: implemented (2026-12-01)
- Related: `spec-176`, `spec-178`, `spec-179`

## Purpose and scope

The review asked for a real separation of the page-icon tabs (emoji, icons,
upload), reuse of the emoji picker by both comment and block reactions, removal
of the textual "Click to add a block" row, optically centered reaction emojis
with a counter gap, local-time comment dates and a send control that stays
inside the comment container.

## Acceptance criteria

A1. **Given** the page-icon dialog, **then** each tab is a component:
`emoji_picker::picker_content`, `icon_picker::icon_grid` and
`icon_picker::upload_tab`. The dialog only owns its shell, tabs and close
behavior.

A2. **Given** a comment or block reaction picker, **then** it uses
`emoji_picker::picker_content` (filter with clear, categorized grid and
category footer), not a second flat grid.

A3. **Given** the end of a page, **then** no "Click to add a block" row is
rendered; clicking the blank area after the last block appends a block.

A4. **Given** a reaction chip, **then** the emoji is ink-centered in a 20 px
box (same technique as page icons), the count has an 8 px gap, and the local
user's reaction uses the accent fill.

A5. **Given** a comment timestamp from the v2 API, **then** it is parsed as
RFC-3339 and displayed in the machine's local timezone.

A6. **Given** a comment composer, **then** the send control stays inside the
same right edge as the separator lines.

## Test scenarios

- `tests/ui.rs`: `iso_timestamps_are_shown_in_local_time`.
- `tests/ui.rs`: `picker_filter_field_fills_and_centers_its_container`.
- `tests/ui.rs`: `comments_are_listed_per_block_with_a_send_icon`.
- `tests/ui.rs`: `each_user_keeps_at_most_one_reaction_per_comment`.
- Screenshots: `discussion`, `iconpicker`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `icon_picker` owns the Material icon grid and upload tab; `page_icon`
  delegates to it.
- `picker_content` is the single emoji picker used by the page-icon dialog,
  comment reactions and the block react toolbar panel.
- The page tail is one invisible click target instead of a labeled row.
- `render_reaction_chip` uses `draw_glyph_centered` for the emoji and an
  explicit 8 px gap before the count.
- `format_timestamp` parses RFC-3339 with `chrono::DateTime` and converts to
  `chrono::Local` before applying the 12/24-hour preference.
- The composer reserves the trailing spacing and adds an 8 px inset so the send
  circle aligns with the separator.

## Plan / tasks

- [x] Extract the icon grid and upload tab components.
- [x] Reuse the full emoji picker for block reactions.
- [x] Replace the add-block row with an implicit click target.
- [x] Center reaction emojis and add the counter gap.
- [x] Format ISO timestamps in local time.
- [x] Keep send inside the composer edge.
- [x] Update tests, screenshots and docs.
