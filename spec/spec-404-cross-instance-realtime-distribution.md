# Spec 404 — Cross-instance realtime distribution

## Purpose and evidence

The realtime hub is process-local: a change committed on node A would not
notify WebSocket subscribers connected to node B. ADR-023 requires ordered
distribution, duplicate-safe resume, bounded logs with explicit resync and
propagation of awareness/presence and access/auth invalidation events.

## Acceptance criteria

- `ClusterEventBus` publishes sequenced `ClusterEvent` envelopes per workspace
  (`Change`, `CrdtUpdate`, `Awareness`, `PresenceLeft`, `AccessChanged`,
  `AuthChanged`) and exposes bounded `resume(since)` pages with earliest/latest
  sequence and `reset_required` when the cursor is older than retained events.
- Subscribers receive live envelopes in order; publishing beyond capacity
  advances `earliest_seq` and forces reset instead of silently missing events.
- A clustered `WorkspaceServer` publishes local change/CRDT/awareness events,
  pulls remote events on every request, publishes remote Change/Awareness/CRDT
  messages to its local hub, removes departed presence, reloads state and clears
  session caches on Access/Auth changes and rebuilds state on reset.
- WebSocket/HTTP servers with a cluster wiring bridge remote events into local
  subscribers; clustered WebSocket connections pull state/events on connect.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — `cross_instance_events_preserve_order_resume_and_fail_over`.
- Existing `tests/realtime.rs` verifies local WebSocket protocol/backlog/resume
  and remains green.

## Design

`src/cluster/events.rs` owns the sequenced per-workspace log, broadcast
subscribers and bounded resume. `WorkspaceServer` keeps a local cursor and
publishes/pulls events; `spawn_cluster_bridge` polls the shared bus into the
local hub when an Axum router is running with cluster wiring.

## Plan / tasks

- [x] Implement sequenced event bus with bounded resume/reset.
- [x] Publish and apply cross-node change/CRDT/awareness/presence/auth events.
- [x] Add cross-node ordering/resume/overflow regressions and commit.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster`.
- Green, existing `tests/realtime.rs` local WebSocket contract remains
  unchanged.
- Limitation: production Redis/Postgres event transport adapter wiring and
  multi-process WebSocket end-to-end execution remain opt-in operational gates;
  the shared bus contract is exercised with the deterministic shared adapter.
