# Spec 372 - Snapshot publication without deep workspace/collaboration clone

Publish read snapshots for HTTP writes without deep-cloning the workspace and
collaboration documents first. Measure the write-path cost at large workspace
sizes, then move publication to copy-on-write/shared immutable state while
preserving snapshot consistency and existing cache semantics.

## Purpose and scope

- Measure the current `workspace_snapshot` publication path in
  `src/server/web/mod.rs` (clone workspace/collab + `Arc` wrap) across workspace
  sizes before changing it; record p50/p95 and allocations in the opt-in perf
  harness.
- Implement snapshot sharing/publication so an HTTP write updates the live
  server state and publishes a new read snapshot without cloning the whole
  workspace/collab (leverage copy-on-write page/block/history state from specs
  246/258/268; publish via `Arc`/immutable versioned state).
- Preserve guarantees: readers see one complete version outside the lock; no
  partial/torn state; cache invalidates only on version change; snapshots remain
  immutable once published; auth/projections from the snapshot keep working.
- Keep single-node behavior/semantics unchanged; no multi-node coordination.
- Out of scope: multi-node shared cache, removing the global workspace write
  mutex (spec 373), changing persistence formats.

## Evidence

- `src/server/web/mod.rs` defines `WorkspaceSnapshot` and `workspace_snapshot`
  which clones `server.workspace` and `server.collab` while holding the server
  lock and caches by version/collab_version; `AppState` holds the cache.
- `docs/engineering/performance-roadmap.md` §6/§7 lists deep snapshot publication as a
  known bottleneck and suggests measuring write p95 before changing it; specs
  246, 258, 268, 143, 150, 151 document snapshot/copy-on-write work.
- `tests/perf.rs`/`tests/load.rs` provide the opt-in measurement harness;
  `tests/web.rs`/`tests/authorization.rs` cover read snapshot behavior.

## Acceptance criteria

- Given a baseline run on a large workspace, then the write-path snapshot
  publication time/allocations are recorded before optimization and the chosen
  approach is justified by that measurement.
- Given an HTTP write mutates a page/block/collab entry, when it publishes the
  read snapshot, then the new snapshot reflects the write and does not clone
  unchanged workspace/collaboration data (publication allocations/time scale
  with the changed data, not total workspace size).
- Given a concurrent reader on the previous snapshot while a writer publishes a
  new one, then the reader sees a complete old or new version, never a mixed
  workspace/collab pair; existing version/collab_version cache semantics hold.
- Given an authorization/projection read from the snapshot, then results are
  identical to before for the same state; no extra clone of the whole workspace
  is introduced in projection paths.
- Given the benchmark, then publication time/allocation improvement is recorded
  in `docs/engineering/performance-roadmap.md` and the public API/behavior remains unchanged.
- Given all existing HTTP/web/authorization/persistence tests, then they pass
  without relying on implementation details of snapshot cloning.

## Test scenarios (written before implementation)

1. `tests/perf.rs` baseline/after: snapshot publication p95/allocated bytes for
   workspace sizes with/without large collab/history; record results.
2. `tests/web.rs`: write then read snapshot sees new version; cached snapshot
   reused when version unchanged; concurrent read/write consistency under
   repeated requests.
3. `tests/authorization.rs`: projected reads from published snapshot under
   share changes mimic previous behavior.
4. Persistence/CRDT regression: workspace/collab mutations still persist and
   versions advance correctly; no unsafe aliasing/mutation of published data.

## Design

- Keep the published `WorkspaceSnapshot` immutable; instead of cloning the
  whole docs, build the snapshot from the already shared/copy-on-write state
  (or switch the server state to an `Arc`/persistent structure whose new version
  is cheaply produced from the old one). If full removal of the clone requires
  an upstream structural change, document the lowest-cost equivalent using the
  existing CoW primitives.
- Keep the snapshot cache and locking rules explicit; avoid holding the server
  lock during serialization (existing rule).
- Update roadmap numbers and architecture notes.

## Plan

- [ ] Add baseline perf measurements and failing consistency/allocation tests.
- [ ] Implement snapshot publication sharing and update callers.
- [ ] Re-run performance benchmarks and correctness suites; record numbers.
- [ ] Update docs/performance-roadmap and architecture notes.

## Verification

- Perf evidence shows publication cost no longer scales with deep clone of all
  workspace/collab data; consistency/cache/auth tests pass; full core/desktop
  gates green.
