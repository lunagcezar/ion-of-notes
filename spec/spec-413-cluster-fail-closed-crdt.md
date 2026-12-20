# Spec 413 — Fail-closed cluster state, events and CRDT consistency

## Purpose and evidence

Resolve R7-05. Clustered reload ignores store load failures, event resume
failures silently skip updates, WebSocket CRDT bypasses the lease/reload
wrapper, `CrdtStore` resets per request and remote CRDT events are not applied;
reset_required does not notify connected clients.

## Acceptance criteria

- `sync_cluster_state` returns a fallible result; clustered request/WS paths fail closed with 503 (or explicit error) when shared workspace/collab load fails or returns missing authoritative state, never serving stale authorization/state.
- Event-bus resume/publish failures are observable and fail closed for auth/request dispatch; retry occurs; `reset_required` forces connected WebSocket clients to receive `Resync` and local state reload.
- WebSocket CRDT updates and sync route through the same lease + shared-store reload + revision commit path as HTTP mutations.
- `CrdtStore` is preserved across requests (only missing pages seeded lazily); remote `CrdtUpdate` envelopes are applied to local CRDT state before rebroadcast, preserving Yrs convergence.
- Tests cover two-node CRDT convergence, WS CRDT vs HTTP lease contention, revoked-session WS, event-bus failure/reset resync, and shared-store outage fail-closed.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — outage, CRDT convergence, WS CRDT/lease, reset resync, revoked WS.
- `tests/crdt.rs` / `tests/realtime.rs` — local regressions.

## Design

Add fallible state/event sync helpers, route WS CRDT through a clustered mutation helper, keep CRDT documents keyed by page and apply remote updates via Yrs, and broadcast `ServerMessage::Resync` on reset to affected sessions.

## Plan

- [x] Make reload/event sync fallible and fail closed.
- [x] Apply remote CRDT events and preserve CRDT store identity.
- [x] Route WS CRDT through lease/revision path; resync on reset.
- [x] Add outage/CRDT/WS regression suite.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster --test crdt --test realtime`.
- Clustered reload and event resume/publish failures return 503 (or explicit
  storage failure) and queued events retry; reset emits `Resync`; WS CRDT
  updates use the shared lease and commit the revision; remote CRDT updates
  apply to the preserved store and converge across two nodes; revoked sessions
  close WebSocket connections.
