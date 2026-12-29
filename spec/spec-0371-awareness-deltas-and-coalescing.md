# Spec 371 - Awareness deltas and coalesced updates

Stop broadcasting the complete participant awareness list on every cursor or
selection change. Send incremental awareness updates/removals with server-side
coalescing while preserving authorization filtering, reconnect snapshots and
correctness across joins/leaves.

## Purpose and scope

- Extend the realtime protocol with incremental awareness messages (member
  updated/removed; batch/delta form) and keep a full snapshot on join/reconnect
  (including resumed sessions).
- Server hub: coalesce rapid awareness updates per session over a short frame/
  interval, broadcast only changed entries to authorized subscribers, and emit
  removal on disconnect/page change; preserve session-identity overwrite and
  page/block/index validation (spec 140).
- Client (`src/remote/awareness.rs` and desktop CRDT session): apply deltas to
  the local awareness map, handle out-of-order/repeated deltas and missing
  snapshots safely, and keep the one-entry pending cursor flush on reconnect.
- Keep payload/documentation/backward compatibility policy explicit (unknown
  message handling, protocol version notes) and update `docs/api-contract.md`.
- Out of scope: cursor compression algorithms beyond deltas/coalescing,
  cross-node bus (multi-node group), presence features beyond awareness.

## Evidence

- `src/server/realtime.rs` defines `Awareness`/`ServerMessage::Awareness` and
  broadcasts the full `members` vector on every `update_awareness`; roadmap §6
  lists "Awareness broadcasts build and deliver a full participant list per
  update" as a known bottleneck; §7 suggests publishing `AwarenessUpdated`
  deltas and coalescing cursor events.
- `src/server/web/websocket.rs` filters awareness entries per recipient
  (spec 140); `src/remote/awareness.rs` buffers one pending update while
  offline (spec 122); specs 287 benchmark WebSocket delivery/resume/memory.

## Acceptance criteria

- Given N subscribed clients and one client moving its cursor repeatedly within
  a coalescing interval, when updates are published, then recipients receive a
  bounded coalesced delta containing only changed participant data instead of N
  copies of the full member list per raw update.
- Given a client joins/reconnects/resumes, when it receives awareness, then it
  gets a complete consistent snapshot for its authorized pages and can apply
  subsequent deltas without missing entries.
- Given a participant disconnects or loses access, when awareness changes, then
  subscribers receive removal/invalidated data so stale remote carets do not
  remain indefinitely; unauthorized participants/pages are never leaked.
- Given rapid join/update/leave interleavings, when deltas coalesce, then the
  final client awareness state equals the server's authoritative final state
  (no resurrected removed member or lost latest cursor).
- Given identity spoofing attempts or invalid page/block/index payloads, when
  processed, then server identity validation still rejects/filters them;
  deltas cannot inject another member id.
- Given the offline pending cursor path, when the client reconnects, then the
  latest pending awareness is flushed and reconciled with the reconnect
  snapshot.
- Given the opt-in WebSocket benchmark (spec 287), then before/after delivery
  bytes/messages for cursor updates improve and results are recorded in
  `docs/engineering/performance-roadmap.md`.

## Test scenarios (written before implementation)

1. `tests/realtime.rs`: join/update/leave delta sequences, coalescing counts,
   reconnect snapshot, unauthorized filter, spoof/invalid payload rejection,
   removal propagation.
2. `tests/remote.rs` + `tests/crdt.rs`/`tests/ui_crdt.rs`: client delta
   application, out-of-order/reconnect, pending awareness flush and final-state
   equivalence with full snapshots.
3. WebSocket benchmark/adapter tests: bounded message size/count for repeated
   updates; existing protocol tests updated for documented message shapes.
4. Documentation/contract tests: API/WebSocket protocol docs match messages.

## Design

- Add delta/batch message variants alongside or replacing full `Awareness`
  broadcasts according to the protocol version policy; generate snapshots only
  on join/resync.
- Coalesce in the hub (e.g., latest per member per tick) using existing
  tokio/broadcast or a bounded queue; avoid per-recipient full-list cloning and
  preserve per-recipient page filtering.
- Keep authoritative state in the hub and client maps keyed by session id; apply
  updates idempotently.

## Plan

- [ ] Add failing hub/client tests for deltas, coalescing, removal and
  reconnect.
- [ ] Implement server delta/coalescing and protocol message types.
- [ ] Update remote/CRDT client handling and pending flush behavior.
- [ ] Update docs and benchmark; run realtime/remote/crdt/web tests.

## Verification

- Byte/message count for repeated cursor updates is bounded and reduced; all
  delta/reconnect/auth/spoofing tests pass; final state reconciliation proven;
  benchmark numbers recorded.
