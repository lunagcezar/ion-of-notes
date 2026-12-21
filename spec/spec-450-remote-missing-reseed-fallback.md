# Spec 450 - Preserve peer history when a remote change has no reseed update

## Purpose and evidence

Resolve R11-01. When the REST origin never seeded a page's CRDT document,
`ChangeWithReseed` carried no replacement update. The peer dropped its
existing history-preserving document instead of reseeding it locally, so a
client holding the previous document received only fresh lazy inserts and
retained duplicate old text.

## Acceptance criteria

- Given origin A has no CRDT document for a page and peer B has one, when A
  commits a REST page change or full workspace replace, then B preserves its
  document history through a local history-preserving reseed from the latest
  authoritative snapshot.
- Existing baseline clients syncing to B converge to exactly the new title and
  block text once for both page PATCH and full Replace.
- Documents for pages that no longer exist are still dropped, and carried
  replacement updates continue to apply before later `CrdtUpdate` events.

## Test scenarios

- `tests/cluster.rs`: origin without CRDT document; peer B and baseline client
  hold the page document; A PATCHes the page; B catches up and baseline
  converges exactly once; A replaces the whole workspace and B converges again.

## Plan

- [x] Track successfully applied remote reseed pages.
- [x] Fall back to local history-preserving reseed for existing pages not
  covered by a carried update; drop only deleted pages.
- [x] Add origin-without-document PATCH and Replace regressions.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster origin_without_crdt_document_preserves_peer_history_on_rest_and_workspace_replace` produced concatenated old and new block text.
- Green, the same regression passes for both REST PATCH and full workspace Replace; `cargo test --locked --no-default-features --test cluster --test crdt` remains green.
- Remote `ChangeWithReseed` applies usable carried updates, drops only pages removed from the workspace, and locally history-preserves existing documents missing a carried update or failing to apply it.
