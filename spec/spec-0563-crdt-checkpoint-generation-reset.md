# Spec 563 - CRDT checkpoint generations and stale-client reset protocol

## Purpose and scope

Close the retained-history fallback: synced CRDT generation documents kept
operations indefinitely so stale clients could always merge a diff. This spec
adds compact checkpoints with generation metadata, explicit resets for stale
clients, rejection of stale-generation updates, and cluster propagation.

## Acceptance criteria

- `CrdtStore` tracks a checkpoint generation and retained-history operation
  baseline in a typed Yrs metadata root excluded from document fingerprints.
- When retained history exceeds the configured operation budget (default 4096;
  configurable with `set_crdt_checkpoint_history_ops`) during an authoritative
  replacement or a CRDT update, the plan builds a compact fresh checkpoint
  document from the current page snapshot with a deterministic checkpoint
  client id, increments the generation and records a new operation baseline.
- Checkpoints persist atomically with the mutation (cluster CRDT state uses the
  compact checkpoint bytes; single-node applies the planned checkpoint after
  persistence succeeds).
- `CrdtStore::sync_with_generation`, `WorkspaceServer::crdt_sync_with_generation`
  and the cluster sync variants return `update`, `state_vector`, `generation`
  and `reset_required`. A client whose known generation differs receives the
  complete snapshot with `reset_required = true`; a current client receives an
  incremental diff. Legacy tuple wrappers reject stale state-vector syncs.
- `CrdtStore::apply_update`/server update paths accept an optional expected
  generation; a stale generation is rejected instead of merging incompatible
  operations. Update outcomes carry `generation` and `reset_required`.
- `ServerMessage::CrdtReset { page_id, update, generation }` broadcasts compact
  full-state replacements to connected clients; `ServerMessage::CrdtSync`
  carries generation/reset metadata; UI `CrdtSession` tracks generation, resets
  its document on generation changes/resets and applies full state.
- Remote HTTP DTOs (`CrdtSyncInput/Output`, `CrdtUpdateInput/Output`) and
  WebSocket messages carry optional generation metadata compatibly
  (`serde(default)`), and remote clients use the detailed sync/update methods.
- Cluster `CrdtReseed` carries `reset` and `generation`; peers install compact
  checkpoint states and broadcast `CrdtReset` to their own clients. Stale
  updates from clients are rejected with `crdt_error`/validation error.
- Existing CRDT convergence, Unicode, lazy-seed separation, repeated
  replacement, cluster reset, and WebSocket tests remain green.

## Test scenarios

- `tests/crdt.rs::checkpoint_generation_resets_stale_clients_and_converges`:
  threshold 0 forces checkpoint on REST replacement; stale state vector +
  old generation gets `reset_required` full snapshot; fresh document has exact
  title/body with no duplicate text; current client sync does not require reset;
  legacy sync with stale vector requires reset; stale-generation update is
  rejected; post-checkpoint edit converges.
- `tests/crdt.rs::checkpoint_compacts_client_edits_and_publishes_reset`:
  threshold 0 checkpoints a client edit, broadcasts `CrdtReset` with the full
  checkpoint update and new generation, and the stale sync reports reset.
- `tests/cluster.rs::clustered_checkpoint_reset_propagates_to_peer_and_stale_clients`:
  REST replacement on node A checkpoints, node A broadcasts reset, node B
  applies the replicated reset and broadcasts the same reset to its clients,
  and a stale peer client receives a reset snapshot with exact content.
- Red/green development evidence: the cluster test initially failed because a
  persisted checkpoint's metadata root decoded as an untyped root and reported
  generation 0; materializing the typed metadata root fixed persistence across
  nodes, after which all targeted regressions passed.

## Implementation

- `src/server/crdt.rs`: `CrdtSyncOutcome`, `CrdtUpdateOutcome`, metadata
  generation/baseline helpers, deterministic checkpoint builder, threshold
  check in reseed/update planning, detailed sync/update methods and reset
  outcomes.
- `src/server.rs`, `src/server/cluster.rs`, `src/server/realtime.rs`,
  `src/server/handlers/crdt.rs`, `src/server/web/websocket.rs`,
  `src/cluster/events.rs`: generation-aware sync/update paths, reset broadcast,
  stale-update rejection and cluster reseed reset propagation.
- `src/client/collab.rs`, `src/remote/crdt.rs`, `src/app.rs`,
  `src/ui/crdt.rs`, `src/ui/apply.rs`, `src/ui/apply/remote.rs`,
  `src/ui/apply/crdt.rs`, `src/ui/remote_worker.rs`: detailed transport calls,
  generation tracking, reset handling and pending-update generation tagging.
- `tests/crdt.rs`, `tests/cluster.rs`: checkpoint convergence/reset regressions.

## Verification

- Focused CRDT (17), cluster (55) and realtime (13) tests passed, including the
  three checkpoint/reset regressions.
- `scripts/powershell/quality.ps1` passed: core 610, desktop 190 (800 gate tests), fmt,
  clippy and docs checks.
- Default `cargo test --locked --all-targets` passed 851 tests.
- External suites with disposable PostgreSQL 16.16 / Redis passed:
  `multi_node_postgres` 52, `postgres_store` 1, `redis_limits` 1; all three
  clippy feature matrices passed.

## Residual limitations

A client that never sends generation metadata remains on the legacy optional
field path; current UI/local/remote clients always track and send generation
once synced. Compact checkpoints retain visible page state and a bounded
post-checkpoint operation history; clients holding a stale generation must
reload the page snapshot rather than merging offline edits made against the
retired generation.
