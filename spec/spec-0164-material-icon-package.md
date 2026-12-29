# spec-164 - Material Symbols icon package

- Status: implemented (2026-11-30)
- Related: `spec-057`, `spec-159`, `spec-163`

## Purpose and scope

Every chrome icon in the window was hand-drawn with `egui::Painter` paths.
That artwork was small but expensive to maintain: each new control meant a new
drawing function, and line weights, optical centers and variants drifted apart.
This spec replaces all hand-drawn icons with a package and keeps one curated,
searchable catalog for the page-icon picker.

The chosen package is **`egui_material_icons` 0.9** with the `outline`
feature. It is the most downloaded package that targets the project's
**egui 0.37** (see `docs/adr/adr-017-icon-package.md`). Emoji and the user's chosen
page letters remain text glyphs; they are not icons.

## Acceptance criteria

A1. **Given** any chrome control (sidebar, tab strip, breadcrumbs, page actions,
block handles, toolbar, dialogs, settings rail, sharing, switcher), **when** it
renders an icon, **then** the glyph comes from the Material Symbols font
registered by `egui_material_icons`.

A2. **Given** the repository source, **when** an icon is needed, **then** no
module outside `ui::icons`/`ui::icon_catalog` paints icon paths with
`painter.line`, `painter.circle_stroke` or `painter.rect_stroke`. The remaining
painter shapes are layout surfaces, remote cursors and text glyphs.

A3. **Given** the page-icon picker's Icons tab, **when** it lists choices,
**then** every cell is a Material icon from the curated `ICONS` table and the
filter matches the icon name or its keywords.

A4. **Given** a page icon, **when** it is stored, **then** it uses
`icon:<name>` from the Material catalog. A workspace loaded with the old
`shape:<name>` prefix is migrated to `icon:<name>` once, so the renderer and
picker never see a legacy icon value.

A5. **Given** the app starts, **when** fonts are installed, **then** the
Material Symbols outline family is registered after the UI fonts, so a later
theme application does not remove it.

A6. **Given** a to-do block, **when** it is checked or unchecked, **then** the
box is a Material `check_box`/`check_box_outline_blank` glyph rather than a
hand-drawn square.

## Test scenarios

- `tests/ui.rs`: `icon_catalog_uses_the_material_icon_font` requires at least
  60 catalog entries, a non-empty codepoint and the Material outline family for
  every entry.
- `tests/ui.rs`: `custom_icon_artwork_was_replaced_by_the_material_package`
  rejects the old `draw_book`, `draw_chat` and `draw_check` functions, the old
  `draw:` catalog field and the legacy `shape:` prefix, and requires the
  `icon:` prefix and the font registration in `palette.rs`.
- `tests/model.rs`: `legacy_shape_icons_are_migrated_to_the_material_prefix`
  loads old values and proves they become `icon:<name>`.
- `tests/ui.rs`: `catalog_metadata_is_lowercase_for_normalized_search` covers
  icon keywords as well as names.
- Screenshots: default window, `ION_OF_NOTES_SHOW=iconpicker-icons`,
  `selection`, `selection-text`, `settings`, `share`, `inbox` and `shortcuts`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `Cargo.toml` adds the optional `egui_material_icons` dependency to the
  `desktop` feature, with `default-features = false, features = ["outline"]`.
- `ui::palette::install_fonts` calls `ctx.add_font` through
  `egui_material_icons::initialize` after `ctx.set_fonts`, so the icon family
  is always present and survives theme switches.
- `ui::icons` keeps the existing `draw_*` helper names used by call sites but
  each body selects a Material glyph (`ICON_ADD`, `ICON_SEARCH`,
  `ICON_SETTINGS`, ...). `draw_material_icon` centers the glyph by its ink
  bounds using the same `Galley::mesh_bounds` rule as emoji (spec-159).
- `ui::icon_catalog::IconGlyph` now stores `name`, `icon: MaterialIcon` and
  `keywords`. The curated table covers the old names and common Notion-like
  page concepts; the picker searches both fields.
- `Workspace::normalize_legacy_icons` rewrites the old `shape:<name>` values
  to `icon:<name>` when a workspace loads. The picker and `draw_page_icon`
  therefore accept only `icon:<name>` (plus `path:` uploads and plain
  emoji/letters); the old artwork and prefix are gone.
- The to-do box, the switch row's speech bubble and the type-menu check mark
  moved into `ui::icons` so no local icon drawing remains.

## Plan / tasks

- [x] Record the red tests and this spec.
- [x] Add and register `egui_material_icons` (outline).
- [x] Replace every `ui::icons` drawing body with a package glyph.
- [x] Replace the catalog with Material icons and searchable keywords.
- [x] Store `icon:` choices and migrate old `shape:` values on load.
- [x] Replace the to-do box, chat bubble and check mark.
- [x] Update `AGENTS.md`, `docs/architecture.md`, `docs/ui-guidelines.md`,
      `docs/requirements.md`, `docs/testing.md`, `docs/index.md`,
      `CHANGELOG.md`, `spec/README.md` and ADR-017.
- [x] Run the full gate and compare the screenshots.
