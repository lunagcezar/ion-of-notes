# Spec 438 - Cluster-safe collaboration document writes

## Purpose and evidence

Resolve R9-02. Roster, role, profile, browser push and digest mutations call
`persist_collab_state` directly or use `AuthStore::delete_account` to persist
collaboration state. With a `ClusterWiring`, those writes bypass the
`ClusterDocumentStore` transaction, durable publication and mutation outcome;
peer nodes miss `AccessChanged`/`AuthChanged` invalidations and can authorize
with stale capabilities.

## Acceptance criteria

- Every collaboration-document mutation persists through one cluster-aware
  path that atomically stores the collaboration document, publication record
  and mutation outcome when clustered.
- Roster/role/membership writes publish `AccessChanged`; session/account
  revocation publishes `AuthChanged`; peers clear caches and reload state.
- Account deletion no longer persists collaboration state through
  `AuthStore::delete_account`; auth and collaboration commits are coordinated
  consistently across auth adapters.
- A two-node test downgrades/removes a member on node A and verifies node B
  revokes HTTP capabilities and live WebSocket CRDT access without an
  unrelated request.

## Test scenarios

- `tests/cluster.rs`: two-node role downgrade, member removal, profile/push
  persistence and cross-node capability/WebSocket revocation.
- `tests/auth.rs` / `tests/sqlite_store.rs`: account deletion atomicity and
  adapter parity after removing the collaboration side effect from the port.

## Plan

- [x] Route all collaboration writes through the cluster document transaction.
- [x] Publish access/auth invalidation events and coordinate account deletion.
- [x] Add two-node roster/auth revocation integration tests.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster cluster_roster_and_account_writes_publish_events_and_revoke_peers` plus auth/sqlite/cluster suites.
- All collaboration-document callers now commit through the candidate cluster transaction path with durable publication; account deletion removes only auth records through the auth port and collaborates through the cluster document transaction; roster/account/session changes publish access/auth events.
