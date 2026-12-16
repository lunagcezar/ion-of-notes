# Spec 269 — Defer JSON encoding for page history

## Purpose and evidence

The release benchmark retained 134 MB for 32 history revisions and ran
JSON encoding while appending each entry. Version history already shares
queued snapshots and the editor now shares unchanged block payloads.

## Acceptance criteria

- Given a version append, then the server can retain a snapshot of the
  page without encoding a complete JSON document on the edit path.
- Given saved history or a history API request, then the snapshot field
  still uses its existing JSON string representation.
- Given a previous in-memory or persisted version, then restoring it
  returns the content of that revision, including rich text and blocks.

## Test scenarios

Record and edit a page, then restore the original from in-memory history
and from a legacy-shaped JSON round trip. Repeat release measurements for
append, retention before and after encoding, and cold and warm writes.

## Plan

- [x] Observe the missing direct history restoration.
- [x] Retain immutable page state and encode a compact string on demand.
- [x] Reuse structured history for previews and restoration.
- [x] Verify the suite and record the release comparison.

The history regression first failed to compile because a stored version
could only be accessed as a string. Direct restoration from the new
snapshot and the legacy JSON round trip passed, along with the full Cargo
suite. The release measurements include the higher first full encoding
cost and the lower append and retained-memory costs.

Status note (spec-282): encoding failures are now returned explicitly through
`PageSnapshot::encoded` and never cached as an empty JSON string.
