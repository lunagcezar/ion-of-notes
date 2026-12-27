# Spec 527 - Projection invalidation and mandatory recovery

## Purpose and scope

Address R16-02/R16-03 recovery requirements from the sixteenth deep code
review. A failed or uncertain clustered persistence attempt must invalidate
the cached projection and force an authoritative reload before this node may
reuse or serve local state. Recovery failure fails closed instead of serving
possibly contaminated state.

## Acceptance criteria

- Failed or uncertain fenced workspace/collaboration writes and failed CRDT
  document persistence mark the node as requiring authoritative recovery and
  clear the cached projection.
- `cluster_projection_is_current` never reuses a cached projection while
  recovery is required; the next clustered request performs a complete
  coherent load or fails closed with 503.
- `reload_after_failure` in clustered mode synchronizes through the coherent
  authoritative snapshot instead of loading workspace and collaboration
  through separate stores.
- A successful coherent load clears the recovery requirement.
- Regression
  `tests/cluster.rs::failed_persistence_requires_recovery_and_fails_closed_until_reload_succeeds`
  proves a rejected mutation followed by unavailable recovery returns 503, a
  recovered request performs a fresh load, and an uncertain post-commit write
  is eventually observed from authoritative state.

## Design

`Runtime` adds `cluster_recovery_required`. `src/server/cluster.rs` exposes
`require_cluster_recovery`, `finish_cluster_recovery` and checks the flag in
`cluster_projection_is_current`; `sync_cluster_state` clears it only after a
complete load. `src/server/persistence.rs` sets it on fenced write, CRDT
persistence and candidate-commit failures and uses coherent sync during
clustered failure reload.

## Verification

`cargo test --locked --no-default-features --test cluster failed_persistence_requires_recovery_and_fails_closed_until_reload_succeeds`
and the full cluster suite.

## Residual limitations

The recovery flag is process-local; every node independently enforces recovery
on its own next clustered request.
