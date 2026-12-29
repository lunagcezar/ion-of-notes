# Third-party notices

- The Hunspell dictionaries shipped with the desktop application come from
  [wooorm/dictionaries](https://github.com/wooorm/dictionaries). Each dictionary
  retains its upstream license in its own directory. The revision, version,
  license declaration and hashes are indexed in the
  [dictionary manifest](vendor/dictionaries/manifest.json).
- Material Symbols are distributed under the Apache License 2.0. The
  `egui_material_icons` wrapper is distributed under MIT. See the
  [icon dependency record](docs/adr/adr-017-icon-package.md).
- Emoji groups and annotations are from the Unicode 13.1 and CLDR data
  distributed with [emoji-rs 0.2.1](https://crates.io/crates/emoji/0.2.1).
  The local table keeps the glyph, group and English and Portuguese names.
  See the [Unicode data license](src/ui/emoji_data/LICENSE-unicode).

Rust dependencies retain their upstream licenses.

- [tray-icon](https://crates.io/crates/tray-icon) and [global-hotkey](https://crates.io/crates/global-hotkey)
  are distributed under MIT or Apache-2.0. Linux tray integration uses
  [ksni](https://crates.io/crates/ksni), distributed under the Unlicense.
- [ashpd](https://crates.io/crates/ashpd), used for Wayland global shortcuts,
  is distributed under MIT.
