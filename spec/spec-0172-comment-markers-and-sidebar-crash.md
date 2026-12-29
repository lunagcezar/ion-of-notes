# spec-172 - Comment markers, Notion-style details and sidebar crash

- Status: implemented (2026-11-30)
- Related: `spec-170`, `spec-171`

## Purpose and scope

Address the review of the comment feature: commented characters need a visible
Notion-like marker, the block popup must show the comment count with the list,
the page header must use image/comment icons, the sidebar must use a real filled
document for pages with content, and hiding the sidebar must not render a
zero-width panel with negative inner space.

## Acceptance criteria

A1. **Given** a comment anchored to characters, **then** those characters get a
soft yellow background and underline in the editor, for every block the
comment touches.

A2. **Given** a block comment counter, **then** the floating list header shows
`Comments (N)` and `N` matches the visible rows.

A3. **Given** Add cover / Add comment, **then** the buttons use image and chat
glyphs, not a document icon.

A4. **Given** a page with content, **then** the sidebar uses the filled Material
`description` glyph; a blank page uses the outlined glyph. Other chrome stays
outlined.

A5. **Given** the sidebar is hidden, **then** its panel is not rendered at all;
the zero-width animation frame cannot create negative inner space.

A6. **Given** a comment row, **then** it shows a small avatar, author, time,
text, actions and reactions.

## Test scenarios

- `tests/ui.rs`: `hiding_the_sidebar_skips_its_panel_instead_of_using_a_zero_width`.
- `tests/ui.rs`: `sidebar_uses_blank_or_filled_document_icons`.
- `tests/ui.rs`: `a_comment_spanning_blocks_counts_once_on_each_block`
  (marker ranges and counts).
- Screenshot: `block-comments` shows the yellow marker, filled sidebar icon and
  `Comments (1)`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `append_comment_ranges` splits rich runs at comment boundaries and applies a
  yellow background/underline `TextFormat`.
- `comment_ranges_by_block` provides the marker ranges; `comment_counts`
  provides the counter.
- The page header uses `draw_image` and `draw_comment` wrappers.
- `egui_material_icons` now enables both `outline` and `filled`; drawing helpers
  force outline by default and `draw_material_icon_filled` is explicit.
- The sidebar panel is rendered only when `view.sidebar_open`; the title bar
  keeps its compact animation without the crashing zero-width panel.

## Plan / tasks

- [x] Add marker ranges and the layouter split.
- [x] Add the popup count and avatar row.
- [x] Use image/comment header icons.
- [x] Add filled/outline document states.
- [x] Guard the sidebar panel.
- [x] Update docs, counts and screenshots.
