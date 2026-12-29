# spec-159 - Optical icon centering and content-sized invite card

- Status: implemented (2026-11-30)
- Related: `spec-009`, `spec-013`, `spec-057`, `spec-068`, `spec-158`

## Purpose and scope

The window uses many glyphs, emoji and hand-drawn icons. The person reported
that they sit visibly high or low in their wells: the invite card, the large
page icon, sidebar page icons, breadcrumb icons, tab icons and the emoji/icon
picker cells. The invite card also had a fixed height that did not follow its
two lines of content.

This spec centralizes the fix in the shared glyph painter and the sidebar card
instead of tuning each surface separately.

Out of scope:

- Re-drawing the hand-built icon artwork or changing its size.
- A new icon catalog or emoji assets.
- Changing the sidebar width, row height or picker dimensions.

## Evidence

The person supplied eight cropped pictures:

1. the invite card, where the person glyph is aligned to the first line and the
   card keeps a large empty bottom area;
2. a large page icon containing the letter `H`;
3. a large page icon containing an emoji;
4. sidebar page rows whose icon sits above the label;
5. the breadcrumb page icon;
6. the tab-strip page icon;
7. emoji picker cells whose faces sit low;
8. icon picker cells whose artwork feels off-center.

The common cause is that text was centered with the font box
(`Align2::CENTER_CENTER` or `galley.size()`), but the visible ink of a font or
color emoji is not centered in that box. Hand-drawn icons were already using
`rect.center()`; they only needed the same contract and the card layout change.

## Acceptance criteria

A1. **Given** any text glyph (letter, symbol or color emoji) drawn in an icon
well, **when** it is rendered, **then** the center of its tight ink bounds
coincides with the center of the well.

A2. **Given** the large page icon, small sidebar/breadcrumb/tab page icons or
an emoji picker cell, **when** it renders, **then** it uses the same shared
centering helper and has no magic per-size offset.

A3. **Given** the invite card, **when** it renders, **then** its height is
derived from the icon plus the two text lines and equal padding, and the icon is
vertically centered against the whole text block.

A4. **Given** the sidebar bottom group, **when** the invite card is shorter,
**then** the scroll list still leaves it visible and the account row remains at
the bottom.

A5. **Given** the icon and emoji picker grids, **when** cells render, **then**
the background cell and the glyph/artwork share the same center.

## Test scenarios

- `tests/ui.rs`: `glyphs_are_centered_by_their_ink_not_the_font_box` lays out
  a real galley and proves the offset uses `mesh_bounds`, not the font box.
- Existing `ui_constants_are_declaration_only_and_even` still passes after the
  fixed invite height token is removed.
- Screenshot states: `selection-text` (page icon, sidebar rows, breadcrumbs,
  tab, invite card), `selection-react` (emoji grid) and `iconpicker-icons`
  (icon grid).
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `ui::icons::draw_glyph_centered` now computes
  `rect.center() - galley.mesh_bounds.center()`. It falls back to the layout
  size only for an empty/whitespace glyph.
- `glyph_visual_offset` and its 14% lift are removed; the helper is the single
  source of optical centering.
- Single-glyph `painter.text(..., CENTER_CENTER, ...)` calls in page icons,
  emoji cells, tab close, badge, avatars, template icons, numbered list markers
  and the settings close control are routed through the shared helper.
- The invite card is built with a `Frame`, a horizontal row and a two-line
  vertical block. The frame sizes itself; the icon is centered by the row's
  default center alignment. `SIDEBAR_INVITE_HEIGHT` is removed and the fixed
  bottom reserve is updated.
- Hand-drawn icon functions keep their existing center-based coordinates.

## Plan / tasks

- [x] Write the failing glyph centering test and this spec.
- [x] Replace the font-box centering in the shared glyph helper.
- [x] Route single-glyph surfaces through the helper.
- [x] Make the invite card content-sized and centered.
- [x] Capture the preview screenshots and run the full gate.
- [x] Update the changelog, requirements, UI guidelines and spec index.
