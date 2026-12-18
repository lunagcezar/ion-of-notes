# Third-party notices

- The Hunspell dictionaries shipped with the desktop application come from
  [wooorm/dictionaries](https://github.com/wooorm/dictionaries). Each dictionary
  retains its upstream license in its own directory. The revision, version,
  license declaration and hashes are indexed in the
  [dictionary manifest](vendor/dictionaries/manifest.json).
- Material Symbols are distributed under the Apache License 2.0. The
  `egui_material_icons` wrapper is distributed under MIT. See the
  [icon dependency record](docs/adr-017-icon-package.md).
- Emoji groups and annotations are from the Unicode 13.1 and CLDR data
  distributed with [emoji-rs 0.2.1](https://crates.io/crates/emoji/0.2.1).
  The local table keeps the glyph, group and English and Portuguese names.
  See the [Unicode data license](src/ui/emoji_data/LICENSE-unicode).
- The vendored Yrs source is based on the published
  [Yrs 0.28.2 revision](https://github.com/y-crdt/y-crdt/tree/1c77e8b456828535ed7e71284cd43a14c5d9c237/yrs).
  The local patch replaces `smallstr` with `compact_str`.
  See the [Yrs MIT license](vendor/yrs/LICENSE-yrs).
- The Unix accessibility bridge uses
  [nexaccess 0.3.0](https://github.com/thirawat27/nexaccess/tree/111548494b3af0ad2700359b4d59de4c6a74fabd).
  The [upstream notices](vendor/nexaccess-notices/NOTICE) and accompanying
  licenses ship with the Linux desktop artifact.

Rust dependencies retain their upstream licenses.
