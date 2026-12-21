# Spec 452 - Refresh WebSocket capabilities after role changes

## Purpose and evidence

Resolve R11-03. The WebSocket upgrade stored a `Connection` capability
snapshot for the socket lifetime. Demoting a connected Member to Guest removed
`UpdateContent` from new HTTP requests and from reconnects, but an existing
socket still passed the CRDT update capability gate while retaining an Edit
page share.

## Acceptance criteria

- Every incoming WebSocket message and outbound event visibility check
  re-resolves the connection from the session store after cluster reload/event
  catch-up, replacing the stored capability snapshot.
- A Member with an Edit share connected over WebSocket is demoted to Guest;
  its next CRDT update returns `crdt_error`, the page is unchanged, and HTTP
  writes with the same token are rejected with 403.
- Revoked sessions still close sockets, and Member writes before demotion
  continue to work.

## Test scenarios

- `tests/realtime.rs`: connect as Member with Edit share, demote via owner API,
  send CrdtUpdate over the existing socket and assert rejection plus unchanged
  page; assert HTTP PATCH is 403.

## Plan

- [x] Replace boolean session validation with connection refresh.
- [x] Refresh before both message dispatch and outbound event visibility.
- [x] Add live Member-to-Guest demotion regression.

## Verification

- Red, `cargo test --locked --no-default-features --test realtime demoted_member_existing_socket_loses_crdt_update_capability` observed the existing Member socket applying a CRDT update after demotion.
- Green, the same test passes: the existing socket gets `crdt_error`, the page is unchanged, and HTTP PATCH with the same token returns 403.
- `refresh_connection` re-resolves the session after cluster event catch-up/state reload before incoming dispatch and outbound visibility checks.
