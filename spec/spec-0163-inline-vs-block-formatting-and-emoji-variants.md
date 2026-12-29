# spec-163 - Inline styles, empty-block Backspace and emoji variants

- Status: implemented (2026-11-30)
- Related: `spec-157`, `spec-158`, `spec-160`, `spec-161`, `spec-162`

## Purpose and scope

Four everyday editing defects remained after the toolbar-anchor fix:

1. Bold, italic, underline, strikethrough and code could be applied to a whole
   block when blocks were selected. Inline styles must only change the selected
   characters; heading/list hierarchy is the block-level control.
2. Backspace on an empty block removed the block but also removed the text
   caret. The caret must land at the end of the previous block (or at the start
   of the following block when the empty block is first).
3. The icon/emoji filter field drew its placeholder and text against the top of
   the field instead of the vertical center.
4. The emoji grid offered only the base people glyphs. It must also offer the
   gender and skin-tone variations.

This spec changes only the presentation/command layer; no data format or API
changes are introduced.

## Acceptance criteria

A1. **Given** a page-level block selection, **when** the floating toolbar
renders, **then** it does not offer inline bold/italic/underline/strikethrough/
code buttons and no command applies those styles to whole blocks.

A2. **Given** selected characters inside one block, **when** a style button or
`Ctrl+B`/`Ctrl+I`/`Ctrl+U`/`Ctrl+Shift+S`/`Ctrl+E` is used, **then** only those
characters change; the rest of the block keeps its annotations.

A3. **Given** block hierarchy, **when** the type menu chooses Heading, Bulleted,
Numbered, To-do, Quote, Callout or Code, **then** the whole block changes kind.

A4. **Given** an empty block with a caret, **when** Backspace is pressed,
**then** the block is deleted and the caret moves to the end of the previous
block. When the empty block is the first row, the caret moves to the start of
the following block. A single-block page is left untouched.

A5. **Given** the icon picker or emoji picker, **when** the filter field renders,
**then** the hint and typed text are vertically centered in the field.

A6. **Given** the emoji grid, **when** it lists people, **then** it includes
gender variants (woman/man) and the five skin tones for the people/hand glyphs,
and searching a variation name finds it.

## Test scenarios

- `tests/ui.rs`: `inline_styles_are_not_applied_to_whole_blocks` (source
  policy: the inline format loop lives in the text-target branch and the
  whole-block format command is gone).
- `tests/ui.rs`: `inline_text_formats_only_touch_the_selected_characters`
  (existing behavior test, still green).
- `tests/ui.rs`: `backspace_on_an_empty_block_targets_a_neighbour` covers
  middle, last, first and single-block pages.
- `tests/ui.rs`: `emoji_grid_offers_gender_and_skin_tone_variants` checks the
  generated variant table and its searchable names.
- `tests/ui.rs`: `picker_filter_field_fills_and_centers_its_container` asserts
  the `min_size(rect.size())` + `Align2::LEFT_CENTER` policy.
- Screenshots: `ION_OF_NOTES_SHOW=iconpicker` and `iconpicker-icons` show the
  filter field centered; `selection` and `selection-text` show that only text
  selections get inline style buttons.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- The toolbar now resolves a live text selection before a page-level block
  selection. Inline style buttons render only in the `Target::Text` branch; the
  `ToggleSelectedBlocksFormat` command was removed so no path can bold a whole
  block. `Target::Blocks` keeps the type menu (hierarchy), color, link,
  comment, reactions and overflow actions.
- `block_ops::backspace_target` is a pure helper for the caret destination.
  `Command::BackspaceEmptyBlock` removes the empty row and records
  `focus_block` plus `focus_block_at_end`; the renderer requests focus and
  stores the caret at the end of the target block.
- The filter field uses `TextEdit::min_size(rect.size())` with
  `Align2::LEFT_CENTER`, so the widget fills the shared `PICKER_FILTER_HEIGHT`
  container and the hint is centered by the same rule as painted rows.
- `emoji_picker` appends a curated gender-variant table and five skin-tone
  modifiers for people/hand bases to the static catalog. The generated set is
  cached in `ctx` temp data and searched by the same `catalog_matches` helper.

## Plan / tasks

- [x] Add the failing policy/behavior tests and this spec.
- [x] Restrict inline styles to text selections and remove the whole-block
      format command.
- [x] Add `backspace_target` and focus the neighbouring block at its end.
- [x] Center the picker filter field.
- [x] Generate and search emoji gender/skin-tone variants.
- [x] Update `AGENTS.md`, `docs/testing.md`, `docs/ui-guidelines.md`,
      `docs/requirements.md`, `CHANGELOG.md` and `spec/README.md`.
- [x] Run the full quality gate and compare the picker screenshot.
