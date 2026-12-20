# Spec 406 — Cross-instance authorization and session consistency

## Purpose and evidence

Authentication and page authorization must not depend on which node receives
the request. Local session caches (30 s) and in-memory workspace/collaboration
projections would otherwise accept revoked sessions or stale share rules on
another node.

## Acceptance criteria

- Clustered nodes resolve sessions from the shared `AuthStore`; a token issued
  or accepted on node A is accepted on node B until revoked.
- Logout, password/reset revocation and account revocation publish an
  `AuthChanged` cluster event; any node clears its resolved-session/ticket
  caches before the next request and then re-resolves against the shared store,
  rejecting revoked tokens with 401.
- Share/member/workspace authorization changes are read from the shared
  collaboration store before every clustered request (and on
  `AccessChanged` events); node B reflects access changes made on node A
  (for example a guest losing access to a shared page gets 403).
- Clustered WebSocket authentication pulls pending events and reloads shared
  state before accepting a connection; realtime tickets/connections remain
  bound to the workspace and current session.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — `session_revocation_and_cross_node_cache_invalidation_are_consistent`,
  `two_nodes_share_revisions_uploads_access_and_restart_recovery` (access
  change section).
- Existing `tests/auth.rs`, `tests/authorization.rs` and `tests/realtime.rs`
  local suites remain unchanged.

## Design

Reuse the existing shared `AuthStore` and `CollabState` persistence ports.
Cluster mode forces reload before dispatch (`sync_cluster_state`), publishes
auth/access invalidation on the event bus and clears local session caches.
Cross-node login/logout/share use cases retain the same server code and public
contract.

## Plan / tasks

- [x] Publish auth/access invalidation events on mutation paths.
- [x] Reload shared auth/collab state and clear caches across nodes.
- [x] Add revocation and permission-change cross-node regressions.
- [x] Document security consequences and commit.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster`.
- Green, existing `tests/auth.rs`, `tests/authorization.rs`, `tests/realtime.rs`.
- Limitation: browser realtime single-use tickets are issued in a node's local
  ticket store; multi-node load balancing for ticket redemption requires a
  shared ticket adapter or header-token WebSocket reconnect, as documented in
  the multi-node operations guide.
