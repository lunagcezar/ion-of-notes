# Spec 446 - Gate WebSocket CRDT updates by capability

## Purpose and evidence

Resolve R10-03. The WebSocket `CrdtUpdate` path authorized only page share
write access (`can_write_page`) and never checked the connection's
`UpdateContent` capability. A Guest with an explicitly granted `Edit` share
could therefore write through WebSocket even though HTTP PATCH and
`/api/v2/crdt/update` reject the same connection with 403.

## Acceptance criteria

- Given a Guest connection with `UpdateContent` absent, when it sends a
  WebSocket `CrdtUpdate`, then the server rejects the update with a
  `crdt_error` and does not mutate the page.
- The same Guest connection is rejected by HTTP page writes; a Member with an
  Edit page share succeeds over WebSocket.
- WebSocket CRDT sync requires `ReadContent` in addition to page read access;
  authorization still runs after cluster reload under the lease.

## Test scenarios

- `tests/realtime.rs`: Guest with an Edit share rejected by HTTP PATCH and
  WebSocket `CrdtUpdate`; Member with an Edit share updates successfully.
- Existing cluster WebSocket revocation and lease regressions remain green.

## Plan

- [x] Require `UpdateContent` for WebSocket CRDT updates in both local and
  clustered paths.
- [x] Require `ReadContent` for WebSocket CRDT sync and preserve page-share
  checks.
- [x] Add Guest/Member WebSocket authorization regressions.

## Verification

- Red, `cargo test --locked --no-default-features --test realtime guest_with_edit_share_cannot_write_over_websocket_or_http` observed the Guest update broadcast instead of a `crdt_error`.
- Green, `cargo test --locked --no-default-features --test realtime --test cluster --test crdt` (56 passed).
- WebSocket CRDT update requires `UpdateContent` before share write access and sync requires `ReadContent`; Guest with an Edit share is rejected while a Member with an Edit share succeeds.
