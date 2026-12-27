# Spec 511 - Revision-aware coherent cluster projection reuse

## Purpose and scope

Address R15-06 from the fifteenth deep code review. The ordinary clustered
request path called `sync_cluster_state()` on every request, loading the full
combined workspace/collaboration snapshot even when local state already matched
the authoritative durable revisions. Spec 510 measured ~30 MB allocation and
~350-420 ms per typical request.

## Acceptance criteria

- `ClusterDocumentStore::cluster_revisions` provides a cheap authoritative
  revision/marker read (`ClusterRevisions`); adapters without it return `None`
  and keep full-snapshot fallback.
- PostgreSQL reads versions plus `updated_at || xmin` markers in one
  repeatable-read query (no page/block/history load); SQLite reads versions and
  JSON digests; test SharedStore tracks a revision epoch.
- `WorkspaceServer` remembers the coherent projection's authoritative
  revisions after full snapshot loads and successful fenced writes; failure
  reload or cluster attachment clears it.
- `ensure_cluster_projection_current` reuses the local projection when cached
  revisions/markers equal authoritative revisions and local workspace/collab
  versions match; otherwise it performs the existing full coherent snapshot
  load.
- Collab-only mutations without a logical version bump (share/member changes)
  change the authoritative marker and force a reload before authorization; the
  existing share-revocation and websocket tests remain green.
- `prepare_cluster_projection`, remote durable event application, HTTP snapshot
  reads and websocket refresh use revision-aware reuse; explicit reset/recovery
  still forces a full snapshot.
- Regression test
  `tests/cluster.rs::clustered_requests_reuse_coherent_projection_until_revisions_change`
  counts full snapshot loads: repeated reads/writes on one node add zero loads;
  a second node loads once and reuses; a revision change reloads once and then
  reuses while observing the new title.
- Spec 510 clustered benchmark rerun records improvement.

## Benchmark evidence

Debug-profile Windows/PostgreSQL 16, 2026-12-27, clustered_typical
(100 pages/5,000 blocks):

| Operation | Before (spec 510) | After |
| --- | ---: | ---: |
| Sequential PATCH p50 / avg alloc | 357.04 ms / 30,244,355 B | 57.79 ms / 819,264 B |
| Alternating A/B PATCH p50 / p95 / avg alloc | 614.81 ms / 2,955.00 ms / 85,383,747 B | 336.10 ms / 439.70 ms / 29,244,026 B |
| Page GET p50 / p95 / avg alloc | 339.40 ms / 429.08 ms / 35,106,345 B | 15.46 ms / 374.31 ms / 3,331,313 B |
| CRDT update p50 / p95 / avg alloc | 418.08 ms / 558.32 ms / 34,460,310 B | 65.57 ms / 116.21 ms / 2,675,256 B |

`clustered_small` sequential allocation fell 938,807 B -> 217,292 B and GET
allocation 1,301,785 B -> 153,898 B. The typical GET p95 includes the single
first read after the alternating phase, which must reconcile a changed
revision.

## Implementation

- `src/store.rs` adds `ClusterRevisions` and the default-`None` trait method.
- `src/store/postgres/{snapshots,cluster_documents}.rs` adds the lightweight
  PostgreSQL query and trait implementation.
- `src/store/sqlite.rs` implements version+JSON-digest markers.
- `src/server.rs` stores the coherent revision cache in `Runtime`.
- `src/server/cluster.rs` adds remember/forget/check helpers, routes `sync`
  callers through `ensure_cluster_projection_current`, and updates duplicate
  remote-event sync.
- `src/server/persistence.rs` updates the cache only after successful fenced
  writes and clears it on failure reload.
- `src/server/web/{http,websocket}.rs` uses revision-aware reuse for snapshot
  reads and socket refresh.

## Verification

47 cluster tests pass (including new reuse accounting and authorization
revocation tests); clustered benchmark rerun recorded above.

## Residual limitations

- Alternating edits between different nodes still reload the complete coherent
  snapshot once per node switch because revisions differ; loading only affected
  documents is a future optimization. Single-node requests, reads and event
  catch-up reuse the coherent projection.
- Physical Android verification remains out of scope.
