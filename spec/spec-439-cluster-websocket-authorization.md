# Spec 439 - Authorize WebSocket CRDT operations after shared reload

## Purpose and evidence

Resolve R9-03. WebSocket CRDT sync/update handlers check `can_read_page` /
`can_write_page` on local state before `cluster_crdt_sync` /
`cluster_apply_crdt_update` acquire the lease, reload shared state and catch
up events. A page-share or member revocation already durable on another node
can therefore be bypassed for one request.

## Acceptance criteria

- Clustered CRDT sync/update authorization runs inside the lease-protected
  operation after shared workspace/collab reload and event catch-up, or the
  connection is revalidated after an equivalent reload under the lease.
- Revoked/removed WebSocket sessions are rejected before reading page data or
  applying updates; awareness and broadcast visibility use current state.
- A two-node regression revokes page access or removes a member while a node B
  WebSocket is open, then proves the next CRDT sync/update is rejected and page
  content is not leaked.

## Test scenarios

- `tests/cluster.rs`: open authorized node B WebSocket; revoke share/member on
  node A; next CRDT sync/update on node B fails closed and does not leak text.
- `tests/realtime.rs` / `tests/crdt.rs`: single-node CRDT socket regressions.

## Plan

- [x] Move WS CRDT authorization after cluster reload under the lease.
- [x] Revalidate event broadcast/awareness visibility after state sync.
- [x] Add cross-node revocation regressions.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster --test crdt --test realtime`.
- Authorized WebSocket CRDT methods now reload shared state/events under the shared lease before checking page read/write access; socket token revalidation syncs shared state as well. Cross-node share revocation regression rejects both CRDT sync and update without leaking page text.
