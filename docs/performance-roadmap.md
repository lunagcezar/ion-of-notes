# Performance and scale roadmap

The 2026-11-12 reviews identified performance and scale items that are real
but larger than the security hardening session. This document records the
current posture, the deferred work and the measurements needed before changing
the architecture.

## 1. Current posture

- Desktop local mode is in-process. Ordinary page and block writes use the
  bounded persistence worker.
- The remote desktop client sends CRUD and CRDT work through a bounded worker;
  when the queue is full, CRDT updates wait in a pending queue instead of
  blocking the UI (spec-132, spec-141).
- Workspace and collaboration snapshots are serialized as JSON in the JSON
  adapter. SQLite commits both in one transaction and normalizes pages and
  blocks into rows (spec-074, spec-133); only workspace metadata and the
  collaboration document remain JSON in their tables.
- Yrs CRDT covers page titles, block text and structure/properties/database row
  registers (spec-134, spec-135).
- Typing sends only the transaction update and local mode persists through the
  debounced REST write; the sidebar/page are not rebuilt behind the icon picker
  (spec-141).
- Comments build one cached projection per page/data revision; the editor
  highlight is an interval sweep, sidebar rows and picker filters are cached,
  and comment writes/uploads run on the worker (spec-182).
- Comment anchors follow text edits through one character-delta mapping; focused
  block edits keep a block-sized undo patch, and the local desktop commit drains
  through a bounded background store worker (spec-183).
- The Axum adapter runs the synchronous server in `spawn_blocking` behind one
  mutex. v1 and the heavy v2 GETs project and serialize from a versioned snapshot
  outside the lock; HTTP writes publish it. Writes still serialize (spec-143,
  spec-150, spec-151).
- The in-memory request log is capped; resolved sessions are cached for 30 s
  (`spec-145`), so most requests do not touch the auth store.
- SQLite updates one page row and one block row per edit and skips the position
  rewrite unless the order changed (spec-114, spec-116, spec-133).
- The in-memory rate limiter purges expired windows at a bound; the shared
  limiter has a local contingency.
- Webhook events queue in the persisted outbox and the worker sends outside the
  workspace lock (spec-117).
- View/data-source queries materialize only the requested window (spec-118),
  and the renderer jumps to the visible block window through a height index
  (spec-119).

## 2. Deferred work

The 2026-11-12 pass removed the P0 frame-wide clone/diff, normalized emoji
filtering, indexed remote cursors by block and removed duplicate search-body
work (specs 101-104; see `docs/performance-improvements.md`). The items below
remain staged.
| Item | Why it is deferred | Suggested next step |
| ---- | ------------------ | ------------------- |
| Asynchronous remote CRUD | Fixed in spec-132 for page create/delete, invites, shares and version restore. | Add per-operation loading state and cancellation. |
| CRDT coverage for structure/properties/databases | Fixed in spec-134/spec-135: server maps plus desktop seeding, projection and update planning. | Add title/CRDT and schema conflict handling when those become collaborative. |
| Awareness queue while offline | Fixed in spec-122: a one-entry pending cursor is flushed on reconnect. | Add a fixed-port reconnect integration test if the harness becomes stable. |
| Multi-line remote caret overlay | Fixed in spec-123: carets and selections use the laid-out galley. | Add bidi affinity tests if the target scripts require them. |
| Per-block persistence | Fixed in spec-133: blocks live in `workspace_blocks` and single-block edits write one row. | Add an operation log only if block-level history is required. |
| PostgreSQL / Redis | Fixed in spec-137 as optional adapters; realtime fan-out and connection pooling remain per process. | Add a shared realtime bus and pool when multi-instance editing is required. |
| Load and contention tests | `tests/perf.rs` covers workspace size, spec-125 covers mixed invariants, spec-126 adds an opt-in 8-thread read/write harness and spec-129 covers concurrent SQLite connections. | Add multi-process crash recovery tests before multi-node work. |
| Webhook I/O under the workspace lock | Fixed in spec-117/spec-155: events queue, the worker sends outside the lock on the blocking pool. | Keep the worker single and add bounded concurrency/idempotency keys for at-least-once delivery. |
| Blocking CRDT on Tokio workers | Fixed in spec-155: WebSocket sync/update run on `spawn_blocking`. | Add a per-workspace writer actor if write contention grows. |
| Awareness fan-out | Each cursor update broadcasts the full participant list (O(N) build, O(N) delivery). | Publish `AwarenessUpdated` deltas and coalesce cursor events. |
| Deep snapshot publication | HTTP writes publish an `Arc` snapshot but still clone the workspace/collaboration first (spec-151). | Move to page/block `Arc` copy-on-write; measure write p95 by workspace size first. |
| Performance regression gate | `tests/perf.rs` is opt-in and asserts correctness, not latency. | Add a scheduled (not per-PR) benchmark job with recorded artifacts. |
| Large server/UI files | `server.rs`, `sidebar.rs` and `icon_catalog.rs` still carry several responsibilities. | Split by responsibility only when the next feature touches them; see `docs/refactoring-roadmap.md`. |
| Comment frame cost | Fixed in spec-182: one cached projection, indexed grouping, interval sweep, cached excerpts and picker filters. | Add the comment benchmark to the opt-in perf harness when a realistic comment corpus exists. |
| Anchor rebasing / local write | Fixed in spec-183: one `TextEdit` mapping, block undo patches and a bounded background persistence worker. | Profile very large pages before considering an incremental store format. |
| Query-level database pagination | Fixed in spec-118: index selection plus `PageWindow` materializes only the requested slice. | Add keyset cursors on property values if cursor stability becomes a requirement. |
| Renderer height tree | Fixed in spec-119: a Fenwick tree renders only the visible window. | Add a variable-width cache if resizing becomes a measured bottleneck. |
| Three HTTP layers | Fixed in spec-120/spec-121: one auth seam, a bounded parser helper, and `serve_on` now uses the Axum router. | Remove `serve_once` if its parser tests move to the Axum contract suite. |
| Emoji picker first-open scroll | Fixed in spec-156: font-stack crates are optimized in dev/test and the catalog warms in 48-glyph batches; the background renders normally again. | Measure a release `--screenshot` run after adding new emoji entries. |
| Typing pipeline | Fixed in spec-141: transaction-only CRDT updates, no per-key server persist, structural sync only on structural commands, grouped undo snapshots. | Measure p50/p95 of `CrdtSession::local_text` and `commit_edits` at 1 KB/20 KB/100 KB texts. |
| Background render behind overlays | Fixed in spec-141 for the icon picker (backdrop only). | Apply the same overlay rule to large dialogs if profiling shows it. |
| Workspace projection clone | Fixed in spec-141: the projection clones only authorized pages/resources. | Move to borrowed DTOs if allocation profiling shows it matters. |
| Snapshot cache invalidation | Fixed in spec-141: cache keyed by `workspace.version`; writes no longer clear it. | Replace the under-lock clone with an immutable `Arc` snapshot on write. |
| Request actor identity | Fixed in spec-142: member id from the session reaches writes, versions, comments and blocks. | Add the actor to webhook aggregates where they are not already covered. |
| Single-writer workspace mutex | v1 and the heavy v2 GETs read an Arc snapshot outside the lock (spec-143, spec-150); HTTP writes publish it (spec-151); writes remain serialized. | Writes still clone the workspace when publishing; measure write p95 before adding Arc-swapped state. |
| Block lookup index | Fixed in spec-144: derived map with verified fallback; refreshed on page changes, structural commands, server appends and CRDT projection. | Add an orphan/consistency check to the model test suite. |
| Session cache | Fixed in spec-145: 30 s TTL, 1024 entries, logout invalidation. | Move to a shared cache when multiple server instances must revoke across processes. |
| Patch-based undo | Fixed in spec-146: text-only frames record a page patch; structural frames keep a snapshot; undo/redo move the entry. | Move to per-block command patches if page-level patches show up in profiling. |
| Sidebar virtualization | Fixed in spec-147: flat rows painted only inside the clip rect; scroll range preserved. | Move to `show_rows` if the outer scroll area is split in a future redesign. |
| WebSocket query token | Fixed in spec-148: single-use 30 s ticket; `?token=` is rejected. | Keep proxies from logging `?ticket=` (it is single-use and short-lived). |
| Release checksums | Fixed in spec-149: a final job downloads both platforms and publishes `SHA256SUMS`. | Add Sigstore/cosign signing when keyless OIDC is available. |

## 3. Measurement plan

Before changing the persistence model, measure:

1. workspace load time at 1k / 10k / 50k blocks;
2. serialization and SQLite commit time for the same sizes;
3. collaboration log growth and snapshot size;
4. search latency for the same corpus;
5. concurrent remote reads/writes through the Axum adapter;
6. CRDT sync and projection under concurrent edits.

Record the numbers in the spec that changes the model. Do not optimize a
snapshot cost that has not been measured.

### 3.1 Baseline (spec-097, debug build, Windows)

| Blocks | Serialize | Deserialize | Search | CRDT sync | JSON |
| ------ | --------- | ----------- | ------ | --------- | ---- |
| 1k | 27 ms | 20 ms | 0.8 ms | 1.3 ms | 0.6 MiB |
| 10k | 268 ms | 184 ms | 6.1 ms | 0.9 ms | 6.2 MiB |
| 50k | 1272 ms | 899 ms | 29.6 ms | 1.0 ms | 31.1 MiB |

Run it with
`ION_OF_NOTES_PERF=1 cargo test --no-default-features --test perf -- --nocapture`.
These are single-run debug indicators, not release budgets; they show that
whole-document serialization dominates at 50k blocks while search and CRDT sync
stay cheap.

### 3.2 Review baseline (spec-245)

Measured with Rust 1.99.1 on Windows 11 Pro, Intel Core i5-12450H, using the
unoptimized test profile and local synthetic workspaces. The four operation
columns are single samples. Percentiles use 40 samples after one warm-up.
Each page contains 100 blocks and the preview reads the first page.

| Workspace blocks | Serialize | Deserialize | Search | CRDT sync | Bounded preview p95 | Eager preview p95 | Workspace and seed collaboration clone p95 |
| ---------------- | --------- | ----------- | ------ | --------- | ------------------- | ----------------- | ------------------------------------------ |
| 1,000 | 16.9 ms | 12.7 ms | 1.0 ms | 3.2 ms | 7.1 µs | 113.8 µs | 0.94 ms |
| 10,000 | 149.6 ms | 123.6 ms | 9.1 ms | 2.7 ms | 7.2 µs | 91.3 µs | 10.74 ms |
| 50,000 | 897.1 ms | 733.1 ms | 60.0 ms | 2.8 ms | 6.5 µs | 79.6 µs | 64.30 ms |

The contention run used 1,000 pages and 10,000 blocks, with eight threads
issuing 100 in-process requests each through the same lock. The combined
read/write samples were 2.04 ms p50, 5.94 ms p95 and 882.65 ms maximum.
This run does not include HTTP transport, real store I/O or desktop frames.
The clone column measures allocation and copying before the write is queued.

Reproduce in PowerShell with:

```powershell
$env:ION_OF_NOTES_PERF='1'
$env:ION_OF_NOTES_LOAD='1'
cargo test --locked --test perf --test load -- --nocapture --test-threads=1
```

Use 0.1 ms p95 as a preview investigation threshold and 16.7 ms p95 for
work prepared synchronously on the UI thread, based on a 60 Hz frame's
total time. These are diagnostic triggers for repeated runs on the same
machine, with no timing assertions in the functional gate. The 50,000-block
clone already exceeds the latter threshold in this baseline. Spec 246 measures shared immutable
data below.

### 3.3 Copy-on-write snapshots (spec-246)

The same opt-in workloads now share immutable page data, the block lookup
and historical JSON bodies. The populated collaboration fixture holds 50
revisions of one 100-block page. The page-edit sample includes the cost of
copying the edited page when the previous revision is still retained.

| Workspace blocks | Seed clone p95 before | Seed clone p95 after | Populated clone p95 after | Clone and page edit p95 after |
| ---------------- | --------------------- | -------------------- | ------------------------- | ---------------------------- |
| 1,000 | 940.7 µs | 6.7 µs | 25.9 µs | 115.3 µs |
| 10,000 | 10,739.2 µs | 51.7 µs | 43.0 µs | 132.7 µs |
| 50,000 | 64,302.9 µs | 409.1 µs | 145.8 µs | 281.2 µs |

These measurements cover preparing a snapshot. Whole-document JSON
serialization and I/O still run in the worker. Metadata outside the shared
page data and history bodies is copied as before. The comparison is a local
test-profile run and does not measure a single page containing 50,000 blocks.

### 3.4 First mutation and retained memory (spec-258)

The opt-in performance suite includes a single-page workload with 100,
5,000 and 50,000 blocks. It retains the pre-edit workspace for each first
write. The steady series alternates two strings on an already detached page.
The allocator reports requested bytes, including new sizes on reallocations.
These figures describe Rust allocations in the test binary and exclude
allocator overhead, renderer memory and process resident size.

| Blocks in one page | Clone p95 | First edit p50 | First edit p95 | First edit p99 | First edit allocated bytes p95 | Steady edit p95 |
| ------------------ | --------- | -------------- | -------------- | -------------- | ------------------------------ | --------------- |
| 100 | 7.1 µs | 0.13 ms | 0.21 ms | 0.22 ms | 61,803 | 2.3 µs |
| 5,000 | 4.8 µs | 7.63 ms | 11.39 ms | 12.39 ms | 3,122,903 | 3.5 µs |
| 50,000 | 4.6 µs | 71.89 ms | 89.49 ms | 94.31 ms | 31,572,903 | 3.4 µs |

Across 32 retained snapshots of the 5,000-block page, the unchanged copies
added 42,624 live bytes. Editing the page in every revision added 99,967,824
live bytes. Serializing a history entry for that page measured 229.21 ms p95
and 8,390,349 requested allocation bytes p95.

Use the existing 16.7 ms p95 investigation threshold for foreground work.
The 50,000-block first edit and 5,000-block history append exceed that threshold
in this test-profile run. Profile them in a release desktop session before
changing page ownership or when deciding where to serialize page history.
For memory investigations, record both the snapshot count and the number of
distinct page revisions so the two retention workloads are comparable.

### 3.5 Tracing spans

The UI emits structured `tracing` spans at the main frame boundaries, so a
profile can separate rendering, command dispatch, persistence and I/O:

| Span | Boundary |
| ---- | -------- |
| `ui.view_state` | build the immutable `ViewState` snapshot |
| `ui.apply_commands` | apply the collected command queue |
| `ui.commit_edits` | diff, debounce and dispatch persistence |
| `ui.render_sidebar` | sidebar tree and sections |
| `ui.render_content` | page title, blocks and inline comments |

Server-side timing comes from the `tests/perf.rs` harness and the metrics
endpoint; add a span before changing a hot path so before/after numbers share a
boundary.

## 4. Non-goals for this session

- Replacing SQLite with PostgreSQL (available as an optional adapter, spec-137).
- A full CRDT model for every workspace object.
- Multi-node rate limiting beyond the shared SQLite/Redis limiter.
- Multi-node realtime fan-out (the WebSocket hub remains per process).












### 3.5 Release editing and history baseline (spec-267)

The baseline uses Rust 1.99.1 on Windows NT 10.0.26300 with an Intel CPU
(family 6, model 154). Run it with one test thread.

```powershell
$env:ION_OF_NOTES_PERF = '1'
cargo test --locked --release --no-default-features --test perf -- --nocapture --test-threads=1
```

The first-write benchmark clones a workspace before each sample and edits
one text block. Steady writes reuse a private editing copy. Latency and
allocated bytes are reported separately. Runtime memory estimates count
requested allocator bytes and exclude allocator overhead and process RSS.
History encoding and decoding each use one sample over 32 distinct
revisions. These fixtures contain synthetic blocks and use no external
services or desktop rendering.


| Blocks in one page | Clone p95 | First edit p95 | First edit p99 | Steady edit p95 | First edit allocation p95 |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 0.7 µs | 27.1 µs | 27.9 µs | 0.4 µs | 61,803 B |
| 5,000 | 0.8 µs | 4.55 ms | 5.14 ms | 0.4 µs | 3,122,903 B |
| 50,000 | 0.7 µs | 24.33 ms | 26.66 ms | 0.3 µs | 31,572,903 B |

For a 5,000-block page, 32 unchanged workspace snapshots retained 42,624 B.
The same number of edited workspace snapshots retained 99,967,824 B.
Appending page history took 3.37 ms at p95 and allocated 8,390,349 B at p95.
Thirty-two distinct history entries retained 134,223,776 B. Encoding took
123.3 ms, decoding took 114.9 ms and restoring the latest page from its
snapshot took 9.1 ms. Encoded history measured 120,728,119 B.

The difference between first and steady edits motivates sharing unchanged
blocks across page snapshots. The history measurements motivate measuring
append costs, retained bytes and encoding separately after changing history
representation.


### 3.6 Block-level snapshot sharing (spec-268)

The same release workload after introducing copy-on-write block payloads
gave the following comparisons. A page still copies its vector of block
handles on the first write.

| Blocks in one page | First edit p95 before | First edit p95 after | Allocated bytes p95 before | Allocated bytes p95 after |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 27.1 µs | 2.4 µs | 61,803 | 2,094 |
| 5,000 | 4.55 ms | 31.2 µs | 3,122,903 | 41,294 |
| 50,000 | 24.33 ms | 0.83 ms | 31,572,903 | 401,294 |

Thirty-two edited workspace snapshots retained 1,356,336 B, down from
99,967,824 B. The 50,000-block steady write was 0.7 µs at p95. The
single-sample 50,000-block workspace serialization and deserialization
were slower in this run, at 44.9 ms and 159.1 ms respectively, versus
31.7 ms and 111.8 ms in the baseline. Encoded sizes stayed the same.
History retained the same byte count and is measured separately.


### 3.7 Deferred page history encoding (spec-269)

In the same release harness, history append dropped from 4.91 ms to
1.0 µs at p95 and requested 1,877 B at p95 instead of 8,390,349 B.
Thirty-two distinct revisions retained 1,317,708 B before encoding and
108,599,918 B after every entry was encoded and cached. The earlier
representation retained 134,223,776 B immediately after recording the
same revisions.

The first full encoding of all 32 newly recorded revisions took 310.6 ms.
Re-encoding with the snapshot strings cached took 166.9 ms, compared with
160.1 ms in the prior run, when the strings were already produced by
append. Encoded history size remained 120,728,119 B. The current encoding
format still writes the full history document, so the cold cost moves to
the first serialization. This case is distinct from appending a revision.


### 3.8 Concurrent editing over HTTP and SQLite (spec-270)

The release command from section 3.5 also starts an Axum loopback listener
with a temporary SQLite database. Two Yrs clients write to the same
block while two readers alternate between a page, the workspace page list
and a page's eight seeded versions. The workspace has 50 pages with
200 blocks each.

| Request | Samples | p50 | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| CRDT update | 32 | 34.56 ms | 43.17 ms | 43.70 ms |
| Read page | 24 | 2.10 ms | 38.52 ms | 40.75 ms |
| List pages | 24 | 0.62 ms | 42.05 ms | 44.30 ms |
| Read history | 24 | 29.32 ms | 58.14 ms | 63.34 ms |

All edit markers remained visible through the API and the reopened SQLite
store. This is a single-process loopback workload using HTTP CRDT
requests. WebSocket fan-out, network latency and multi-instance operation
are outside the measured workload.

### 3.9 Real save-path history persistence (spec-285)

The release command from section 3.5 also runs
`perf_history_persistence_save_path`: 32 distinct revisions of a 5,000-block
page are saved through `WorkspaceServer::persist` with the JSON and SQLite
adapters. Append latency is unchanged from section 3.7; this table reports
only the first (cold) and repeated (warm) whole-document history saves and
the bytes retained after the first encoding.

| Operation | Result |
| --- | ---: |
| History append (spec-269 baseline) | 1.0 µs p95 |
| Retained cached bytes after first encoding | 111,173,483 B |
| JSON collab document | 120,730,193 B |
| JSON save path cold history persist | 916.2 ms |
| JSON save path warm history persist | 541.1 ms |
| SQLite database | 125,235,200 B |
| SQLite save path cold history persist | 3,124.8 ms |
| SQLite save path warm history persist | 837.4 ms |
| SQLite history load | 645.9 ms |

This is a single release run on the same Windows host. Cold and warm JSON
saves include the workspace document, and SQLite saves include the
normalized workspace rows plus the single collaboration JSON column. The
difference between cold and warm measures the deferred snapshot encoding
and caching cost.

### 3.10 Incremental SQLite history versions (spec-286)

SQLite now writes each page version to a `collab_versions` row and keeps the
metadata document free of snapshots. Legacy JSON versions load unchanged and
migrate on the next persist. The same release fixture after this change:

| Operation | Spec-285 | Spec-286 |
| --- | ---: | ---: |
| SQLite database | 125,235,200 B | 111,796,224 B |
| SQLite cold history persist | 3,124.8 ms | 2,444.6 ms |
| SQLite warm history persist | 837.4 ms | 226.1 ms |
| SQLite history load | 645.9 ms | 284.6 ms |

The JSON adapter still writes its full history document (cold 1,191.7 ms,
warm 758.1 ms in this run). Incremental JSON history storage remains future
work if the JSON adapter becomes a production-scale target.
