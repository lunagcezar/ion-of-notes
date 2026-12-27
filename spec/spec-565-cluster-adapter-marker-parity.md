# Spec 565 - Cluster adapter marker parity and tested fallback

## Purpose and scope

Close the remaining marker-opt-out gap in the repository: the deterministic
two-node cluster harness (`SharedStore`) returned no page markers and always
reloaded complete coherent snapshots on peer revision changes. It now computes
per-page content markers and supports the delta projection contract just like
PostgreSQL and SQLite, while a dedicated markerless adapter test preserves and
verifies the coherent-snapshot fallback for custom adapters that opt out.

## Acceptance criteria

- `SharedStore::load_cluster_projection` returns per-page markers derived from
  deterministic page content/position.
- `SharedStore::load_cluster_projection_delta` returns metadata head, page
  order, only changed/added pages, removed page ids and collaboration only when
  its revision/marker changed; it increments a delta-load counter.
- The deterministic clustered request test asserts that a peer revision change
  uses one page-delta load and zero full snapshot loads, then reuses the
  reconciled projection.
- A marker-opt-out mode (`markers_enabled = false`) returns no markers and
  `None` for deltas; a dedicated regression asserts the server performs exactly
  one coherent-snapshot fallback reload and zero delta loads.
- PostgreSQL and SQLite marker/delta implementations remain unchanged and
  green.

## Test scenarios

- Updated `tests/cluster.rs::clustered_requests_reuse_coherent_projection_until_revisions_change`
  proves delta loading on revision change with unchanged snapshot-load count.
- New `tests/cluster.rs::markerless_adapter_falls_back_to_whole_snapshot`
  proves the opt-out fallback remains coherent and counted.

## Implementation

- `tests/cluster.rs`: `SharedStore` page marker calculation, delta loader,
  delta counter, markerless mode and both regressions.

## Verification

Focused cluster tests and full cluster suite pass; quality/default gates and
external PostgreSQL suite pass in the final batch verification.

## Residual limitations

External custom `ClusterDocumentStore` implementations can still opt out by
returning no markers/`None`; the server safely falls back to one coherent
snapshot for them, which is now covered by an explicit regression.
