# spec-162 - Stable floating-toolbar anchor after a click

- Status: implemented (2026-11-30)
- Related: `spec-157`, `spec-158`, `spec-161`

## Purpose and scope

Clicking any control in the floating selection toolbar made the toolbar drift
away and the action did not run. The cause was the toolbar using **its own
previous rect** as the anchor after the block editor lost focus: each frame it
placed itself below that rect, so it walked down/right and the next click
missed the moved button.

This spec keeps the toolbar anchored to the caret/selection position in the
text, even while the editor is unfocused.

## Acceptance criteria

A1. **Given** a text selection, **when** a toolbar button is clicked, **then**
the editor may lose focus but the toolbar stays at the same text anchor.

A2. **Given** an unfocused toolbar, **when** another button is clicked, **then**
the toolbar still receives the click and the command applies.

A3. **Given** a click outside the toolbar, **when** it happens, **then** the
inline selection is cleared as before.

A4. **Given** the toolbar has no focus and no text selection state, **when** it
renders, **then** it never uses its own previous rectangle as its position.

## Test scenarios

- `tests/ui.rs`: `toolbar_anchor_comes_from_the_text_not_the_toolbar_rect`
  asserts the editor publishes `block_text_anchor`, the page reads it, and the
  toolbar no longer uses `block_toolbar_anchor`.
- Manual: select text, click `B`/`I`/`U`/color/comment and then a second control
  without reselecting.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `render_block` stores the caret rect in `block_text_anchor` whenever it
  captures the text selection.
- The capture condition also accepts a selection when `view.inline_selection`
  matches, so the caret rect is refreshed after the editor loses focus.
- `page.rs` positions the toolbar from `block_text_anchor` as the fallback.
- Remove the `block_toolbar_anchor` temp data entirely.

## Plan / tasks

- [x] Add the failing anchor policy test and this spec.
- [x] Publish and consume `block_text_anchor`.
- [x] Remove the self-referential toolbar anchor.
- [x] Run the gate.
