# Spec 282 — Report history snapshot encoding errors explicitly

## Purpose and evidence

Review finding R4-07 identified that `PageSnapshot::as_str` replaced a failed
JSON encoding with an empty string stored in the cache. Version history is a
recovery mechanism, so a failed encoding must be explicit instead of silently
persisting an empty snapshot.

## Acceptance criteria

- Given a lazily encoded page revision, then `encoded()` returns the cached
  JSON string or an explicit `SnapshotEncodingError`.
- Given a serialization failure, then `Serialize` returns the error and no
  empty snapshot is persisted; the original page remains restorable in memory.
- Given a legacy JSON snapshot, then its raw approved string is preserved and
  restore failures remain observable.

## Test scenarios

Verify cached encoding and legacy raw preservation in `tests/collab.rs`, and
exercise version history preview handling of encoded snapshots through the
desktop suite.

## Plan

- [x] Observe the silent empty-string fallback in page snapshots.
- [x] Return an explicit encoding error and cache only successful encodings.
- [x] Propagate the error through snapshot serialization and history previews.
- [x] Run the focused regression and full suite.

The history regression first failed to compile because snapshots only exposed
a dereferenced string. With `encoded()` returning a result, cached and legacy
snapshots round-trip and failures propagate instead of becoming empty JSON.
The default Cargo suite passed.
