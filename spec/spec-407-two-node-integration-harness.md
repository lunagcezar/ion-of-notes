# Spec 407 — Two-node integration and interruption harness

## Purpose and evidence

The sixth review (§9.3) required a two-instance acceptance harness covering
cross-node visibility, concurrent edits, reconnection through another instance,
shared media and recovery after interruption. Unit-level port tests are not
enough to prove these seams compose.

## Acceptance criteria

- Two `WorkspaceServer` nodes with shared persistence/auth/content/event/worker
  wiring and distinct node IDs exchange HTTP requests: a page created or edited
  on node A is read and edited through node B and vice versa; concurrent HTTP
  writes serialize and converge in the shared store.
- Video uploaded through node A is downloadable through node B and after a
  fresh node C attaches to the shared state.
- A WebSocket connected to node A receives a live change written through node
  B (cluster event bridge); closing it and reconnecting to node B with the prior
  cursor replays the missed change from the shared collaboration history.
- Aborting node A's HTTP listener while node B serves requests, then starting a
  restarted node C from shared state, preserves acknowledged edits.
- Both read fast paths (v1 snapshot and v2 `prepare_v2_read`) pull cluster
  events and reload shared state before serving so stale local caches cannot
  answer after another node writes.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — `two_node_http_and_websocket_reconnect_survive_an_interruption`,
  plus the direct two-node and concurrent-write tests.
- Existing `tests/persistence.rs`, `tests/remote.rs` and `tests/realtime.rs`
  remain green for single-node behavior.

## Design

Keep the harness in `tests/cluster.rs` using the public `router_with_server`
Axum adapter, `RemoteRest`/`Client`, tungstenite WebSocket handshake with
Authorization headers, and the deterministic shared adapters from specs
401-406. No test uses external services; production multi-node deployment
remains opt-in and separately documented.

## Plan / tasks

- [x] Add the two-node HTTP/WebSocket reconnect/interruption test.
- [x] Ensure HTTP snapshot read handlers sync clustered state.
- [x] Run the combined cluster/HTTP/realtime suites and commit.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster` — 9 passed
  including the HTTP/WebSocket/interruption harness.
- Green, existing realtime, remote and web suites remain green.
- Limitation: the harness uses loopback listeners and deterministic in-memory
  shared adapters; real PostgreSQL/Redis processes, multi-host failure and
  browser single-use-ticket routing remain operational verification gates.
