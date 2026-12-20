# Spec 444 - Use UTF-8 byte offsets at Yrs text boundaries

## Purpose and evidence

Resolve R10-01. Yrs 0.28 documents use `OffsetKind::Bytes` by default, but the
generation reseed path removed `chars().count()` characters as if they were
byte lengths, and the desktop CRDT edit path passed character `TextEdit`
offsets directly to byte-indexed Yrs text operations. Non-ASCII titles, block
text, accented prefixes or emoji could corrupt text or underflow inside Yrs.

## Acceptance criteria

- Given non-ASCII or emoji page content, when a REST edit reseeds an existing
  CRDT document, then a client holding the previous state converges to the
  exact new text without panics or duplicated suffixes.
- Given a block with accented or emoji text, when the desktop session inserts,
  replaces or deletes at character offsets, then the emitted CRDT update
  projects the exact edited text.
- Comment anchors remain character-based and unaffected by the CRDT byte
  conversion.

## Test scenarios

- `tests/crdt.rs`: non-ASCII title and body REST edit, state-vector sync and
  old-client convergence.
- `tests/ui_crdt.rs`: local insert/replace/delete after accented text and emoji,
  with exact projected results and no panic.

## Plan

- [x] Convert generation reseed deletion lengths to UTF-8 bytes.
- [x] Convert desktop `TextEdit` character offsets to byte ranges at the Yrs
  boundary.
- [x] Add Unicode convergence and editing regressions.

## Verification

- Red, `cargo test --locked --no-default-features --test crdt rest_edit_reseeds_non_ascii_title_and_body_without_corruption` produced `"Título renovado 😀tigo"` (stale suffix); `cargo test --locked --features desktop --test ui_crdt desktop_local_edits_use_utf8_byte_offsets_for_unicode_text` produced `"Café 😀! fim"` instead of `"Café 😀 fim!"`.
- Green, `cargo test --locked --no-default-features --test crdt --test cluster` (42 passed) and `cargo test --locked --features desktop --test ui_crdt` (9 passed).
- Generation reseed deletion lengths and desktop CRDT ranges now use UTF-8 byte offsets while comment anchors keep character-based `TextEdit` offsets.
