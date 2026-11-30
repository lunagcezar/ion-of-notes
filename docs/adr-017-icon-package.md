# ADR-017 - Material Symbols icon package

- Status: accepted (2026-11-30)
- Supersedes: the hand-drawn chrome icons described by `spec-057`
- Related: `spec-159`, `spec-164`

## Context

The window had grown a hand-drawn icon set: `ui::icons` painted every chrome
glyph with lines, circles and rectangles, and `ui::icon_catalog` repeated the
same artwork for the page-icon picker. Adding a control meant adding a drawing
function and keeping its stroke weight and optical center consistent with the
rest. The repository asked for a package so icons are maintained as data, not
as painting code.

The desktop stack is **egui 0.37**. Icon crates for egui are tightly coupled to
the egui minor version, because their `FontDefinitions`/`FontInsert` types must
match the application's egui. That rules out several popular crates.

## Options considered

Download figures are the crates.io API values read on 2026-11-30. The lib.rs
pages for these crates were stale at the time (they still showed older
versions), so the crates.io API was used for the final comparison.

| Package | Latest | egui | Recent downloads | Notes |
| --- | --- | --- | ---: | --- |
| `egui-phosphor` | 0.14.0 | 0.36 | ~244k | Most popular, but incompatible without downgrading egui |
| **`egui_material_icons`** | **0.9.0** | **0.37** | **~57k** | Most popular compatible package; one font; outline/filled |
| `egui-remixicon` | 0.34.0 | 0.34 | ~9k | Incompatible |
| `iconflow` | 2.1.0 | none | ~5k | 14 packs, no egui lock; newer and less adopted |
| `egui_phosphor_icons` | 0.5.0 | 0.36 | ~3k | Incompatible |
| `egui-lucide` | 0.2.0 | 0.37 | ~1k | SVG loader and per-icon images; least adopted |

The user asked to decide by popularity. Both sources agree that
`egui-phosphor` is the most popular, but it cannot be used with egui 0.37.
Among compatible packages, `egui_material_icons` is the most downloaded by a
wide margin.

## Decision

Adopt **`egui_material_icons` 0.9** with `default-features = false,
features = ["outline"]`, behind the existing `desktop` feature.

- Use Material Symbols **outline** for all chrome icons so the interface keeps
  the line-art character of the reference pictures.
- Keep a curated `ICONS` table for the page-icon picker instead of exposing the
  package's 4,000+ names; the table has stable names and search keywords.
- Store page icons as `icon:<name>`. `Workspace::normalize_legacy_icons`
  rewrites the old `shape:<name>` prefix to `icon:<name>` on load, so the
  renderer and picker never contain a legacy icon value.
- Register the font in `ui::palette::install_fonts` after `set_fonts` so a
  theme change cannot replace it.

## Consequences

- Chrome icons are consistent and no longer need painting code.
- The visual language is Material Symbols, not a Notion clone. The outline
  variant keeps it close to the reference line icons.
- The dependency must be updated in lockstep with egui: `egui_material_icons`
  0.9 requires egui 0.37. The next egui upgrade must wait for a matching icon
  crate release, or switch to a version-independent package such as
  `iconflow`.
- The Material Symbols font is Apache-2.0; the wrapper crate is MIT. Both are
  permissive and compatible with this project's MIT license. Attribution is
  recorded here and in the package metadata.
- Emoji, user-uploaded image references and title letters are still text
  glyphs; the package replaces icon artwork only.
