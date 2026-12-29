# spec-168 - Emoji categories and localized descriptions

- Status: implemented (2026-11-30)
- Related: `spec-157`, `spec-158`, `spec-163`, `spec-164`

## Purpose and scope

The page-icon picker now groups emoji into the reference categories, remembers
recent choices, shows category headers while scrolling and localizes the
descriptions and category names. The Icons tab keeps the Material catalog with
English names. The Custom tile is the entry point for the upload flow; the
image-decoding pipeline itself remains a separate decision (see
`docs/backlog.md`).

## Acceptance criteria

A1. **Given** the Emoji tab, **then** the grid is split into Recent, People,
Animals & Nature, Food & Drink, Activity, Travel & Places, Objects, Symbols,
Flags and Custom sections, each with a visible label.

A2. **Given** scrolling, **when** the viewport crosses a section, **then** the
active category in the bottom bar follows the first visible section.

A3. **Given** a category tab, **when** it is clicked, **then** the grid jumps to
that section and the tab becomes active.

A4. **Given** a picked emoji, **then** it is stored at the front of the Recent
list (deduplicated, capped at 16) and the page icon is set.

A5. **Given** a Portuguese UI locale, **then** emoji descriptions come from
the `emoji` crate's CLDR annotations (`pt`), with English fallback. Category
names use the locale keys. Icons stay in English.

A6. **Given** the Custom tile, **when** it is clicked, **then** the Upload tab
opens. The custom image pipeline is not part of this spec.

A7. **Given** the Icons tab, **then** each cell is a Material icon with its
English name as the tooltip (for example `intravenous bag`).

## Test scenarios

- `tests/ui.rs`: `emoji_categories_and_portuguese_descriptions_are_available`
  checks the English/Portuguese names differ and every sampled emoji maps to a
  known category.
- Screenshot: `ION_OF_NOTES_SHOW=iconpicker` shows Recent, People, headers and
  the category bar.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `ui::emoji_categories` defines `EmojiCategory`, localized labels, Material
  category icons and the CLDR mapping.
- `emoji` 0.2 (feature `pt`) supplies CLDR annotations. `eo` falls back to
  English because that crate has no Esperanto annotation feature.
- `emoji_grid_sections` builds virtualized header/cell rows, uses the scroll
  offset for the active section and a temp-data scroll request for tab jumps.
- `IonOfNotesApp` stores the active category and recent glyph list; commands
  `SetIconCategory` and `PushRecentEmoji` keep rendering pure.
- Category names are locale keys in `locales/en.yml`, `pt-BR.yml` and `eo.yml`.

## Plan / tasks

- [x] Add the failing category/localization test and this spec.
- [x] Add `emoji_categories` and the `emoji` dependency.
- [x] Add sectioned grid, headers, active tracking and jumps.
- [x] Add Recent state and the category bar.
- [x] Route the Custom tile to Upload.
- [ ] Upload/custom image decoding and paste (separate dependency/security
      decision; see `docs/backlog.md`).
- [x] Update docs, counts and screenshots.
