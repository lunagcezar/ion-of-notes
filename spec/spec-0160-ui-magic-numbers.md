# spec-160 - Centralize remaining UI layout magic numbers

- Status: implemented (2026-11-30)
- Related: `spec-072`, `spec-159`

## Purpose and scope

The icon-centering pass exposed a few layout literals that bypass
`ui::constants`: picker cell sizes, glyph sizes and insets, avatar sizes,
template icons and selection-toolbar panel sizes. This spec moves those values
to named `constants.rs` tokens so the surfaces cannot drift apart again.

Out of scope:

- Hand-drawn icon path coordinates, which intentionally stay in `icons.rs`.
- Data-driven dimensions such as table column ratios.
- A full rewrite of every dialog size; only the icon/picker/avatar/toolbar
  values that are part of the same surfaces are moved in this pass.

## Acceptance criteria

A1. **Given** the page-icon picker, **when** it renders, **then** its dialog
size, padding, tab size/radius, filter height, shuffle button, grid cell size,
cell gap, emoji glyph size and icon inset all come from `ui::constants`.

A2. **Given** the reaction emoji grid, **when** it renders, **then** it uses the
same picker cell/gap/glyph tokens as the page-icon picker.

A3. **Given** the template library and sharing members list, **when** their
icon wells and avatars render, **then** their sizes and radii come from named
tokens.

A4. **Given** the block selection toolbar, **when** a color, link, comment,
reaction or overflow panel opens, **then** its size and the reaction grid height
come from named tokens.

A5. **Given** `cargo test --features desktop --test ui`, **when** the policy
test scans the constants, **then** the new tokens are declaration-only and use
even values.

## Test scenarios

- `tests/ui.rs`: a policy test asserts the new picker/avatar/template/toolbar
  tokens exist and that the owning modules reference them instead of the
  removed literals.
- Existing `ui_constants_are_declaration_only_and_even` covers declaration-only
  and even values.
- Screenshot states: `iconpicker`, `iconpicker-icons`, `selection-react`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- Add a **Picker, avatars and templates** section to `constants.rs` with
  semantic names for the picker dialog/cells, icon inset, glyph sizes, template
  well and avatar.
- Add **Selection toolbar panel** tokens for the color/link/comment/reaction/
  more panel sizes and the reaction grid height.
- Replace the literals in `page_icon.rs`, `emoji_picker.rs`,
  `dialogs/templates.rs`, `dialogs/sharing.rs` and
  `render/content/toolbar.rs`.
- Use existing `STROKE_EMPHASIS`, `FONT_CLOSE`, `SPACE_*` and `ROW_RADIUS`
  where the value already has a token.

## Plan / tasks

- [x] Write the failing policy test and this spec.
- [x] Add the named constants.
- [x] Replace the literals in the owning modules.
- [x] Run the gate and screenshot checks.
- [x] Update the changelog and spec index.
