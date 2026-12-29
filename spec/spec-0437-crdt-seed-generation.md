# Spec 437 - Fresh CRDT seed generation after resets

## Purpose and evidence

Resolve R9-01. `CrdtStore::ensure_page` seeds documents with a client ID
derived only from the page id. REST writes reset the document, so changed
content is re-seeded with the same Yrs client id and overlapping clocks,
suppressing updates for clients with an older state vector or colliding item
ids.

## Acceptance criteria

- A recreated CRDT document uses a new seed generation/client id whenever the
  authoritative page generation changes; a live document keeps its identity.
- A client that synced a baseline and sends its previous state vector after a
  REST edit receives the new text and converges.
- Two nodes that seed or reset at different revisions do not reuse colliding
  client ids; remote WebSocket edits after a REST write project and re-sync
  correctly.

## Test scenarios

- `tests/crdt.rs`: baseline sync -> REST page/block edit -> sync with previous
  state vector converges to new content.
- `tests/crdt.rs` / `tests/cluster.rs`: reset/seed generations differ across
  revisions and remote updates after reset project and re-sync.

## Plan

- [x] Key seeded CRDT identity by page generation/revision rather than page id.
- [x] Add state-vector reset and cross-node convergence regressions.

## Verification

- Green, `cargo test --locked --no-default-features --test crdt --test cluster`.
- Fresh documents derive a generation client id from page revision and snapshot
  content; existing documents are rebuilt with a new generation client id and
  replacement operations, so old state vectors receive deletions/insertions
  and converge. Regression tests cover REST reset with a previous state vector
  and independent seeds at different revisions.
