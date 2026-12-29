# Spec 373 - Per-workspace write coordination and workspace mutex reduction

Measure contention on the single `WorkspaceServer` mutex and reduce it where
evidence warrants, moving toward per-workspace write coordination without
changing correctness, authorization or durability. Treat this as a
measurement-first design change with a decision gate, not an automatic rewrite.

## Purpose and scope

- Establish a baseline under realistic concurrent HTTP/WebSocket/CRDT mixed
  read/write load (extend opt-in `tests/load.rs`/`tests/perf.rs`) including lock
  wait time, request p95, and write serialization.
- Compare candidate designs (kept small and compatible with single-node):
  narrower locks around state mutation, a per-workspace writer actor/queue,
  immutable version swap with optimistic checks, or batching; choose based on
  measured benefit and risk. Record the decision (ADR or spec design note) before
  large implementation.
- Implement the selected bounded improvement while preserving ordered
  persistence, snapshot integrity, request actor/authorization, idempotency,
  duplicate/error handling and the existing `WorkspaceApi` transport behavior.
- If measurement shows the global mutex is not a significant bottleneck for
  the target single-node workload, record that evidence and leave it unchanged
  rather than adding complexity.
- Out of scope: multi-node locking/coordination, shared database transactions
  across processes, stateless server rewrite, changing data model.

## Evidence

- `src/server/web/mod.rs` runs the synchronous server in `spawn_blocking`
  behind `Arc<Mutex<WorkspaceServer>>`; reads project from versioned snapshots
  outside the lock (specs 143, 150, 151).
- `docs/engineering/performance-roadmap.md` §6/§7 lists "single workspace mutex serializes
  writes" and suggests measuring before adding Arc-swapped/per-workspace state.
- Existing tests: `tests/load.rs` (8-thread opt-in contention), `tests/web.rs`,
  `tests/persistence.rs`, `tests/authorization.rs`, `tests/crdt.rs`.

## Acceptance criteria

- Given the documented mixed concurrency workload, then a reproducible baseline
  measures lock contention and request/write latency with machine/commit
  metadata before any code change.
- Given a proposed design, then an explicit decision records expected benefit,
  complexity/risk and why alternatives were rejected; large rewrites are not
  accepted without measured evidence.
- Given concurrent writes to different pages/workspaces after the selected
  change, when they execute, then independent work is not unnecessarily
  serialized (if the selected design supports it) and the observed p95/metadata
  improves or no regression is introduced; all writes still get atomic,
  consistent state and persistence.
- Given writes to the same page/workspace, then order-dependent semantics,
  version increments, authorization checks, request actor attribution and
  error/idempotency behavior remain identical to before.
- Given a storage failure during a write, then the server state and published
  read snapshot remain consistent and recoverable as defined by existing
  persistence rules; no partial mutation escapes to readers.
- Given the final state, then all behavior tests pass and `docs/performance-
  roadmap.md` records the decision, measurement and outcome.

## Test scenarios (written before implementation)

1. Opt-in concurrency benchmark: baseline and post-change p50/p95, lock wait
   and throughput for reads/writes on distinct and same pages; record artifacts.
2. `tests/web.rs`/`tests/persistence.rs`: correctness under concurrent
   requests including write failures and snapshot consistency.
3. `tests/authorization.rs`: concurrent principals/writes never cross access
   boundaries or misattribute actors.
4. `tests/crdt.rs`/`tests/realtime.rs`: CRDT updates and REST writes remain
   consistent when coordinated through the new boundary.
5. Stress/invariant tests (`tests/load.rs`-style) with unique temp stores.

## Design

- Prefer an incremental extraction: first measure and narrow critical sections
  or introduce a write-coordination boundary only where safe; keep the server
  lock as a fallback until correctness is proven.
- Do not add traits/abstractions unless a second implementation or test seam
  exists (repo guideline). Keep persistence ordering/durability rules in the
  existing coordinator.

## Plan

- [ ] Add/extend the opt-in contention benchmark and capture baseline.
- [ ] Evaluate designs, write the decision note, and only then implement the
  agreed slice with failing concurrency/correctness tests.
- [ ] Run full test gates and post-change benchmark; update roadmap.

## Verification

- Measured decision documented; behavior/correctness tests and full gates pass;
  post-change benchmark shows documented improvement or an evidence-backed
  decision to keep the current mutex.
