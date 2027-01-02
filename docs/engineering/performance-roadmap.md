# Performance and scale roadmap

See [the reproducible benchmark and comparison protocol](benchmarking.md) for
the required environment fields, alternating-order comparison method and
artifact rules before publishing any cross-application numbers.

The 2026-11-12 reviews identified performance and scale items that are real
but larger than the security hardening session. This document records the
current posture, the budgets and measurement method, current and historical
results, known bottlenecks and future investigations.

## 1. Objectives

- Keep the desktop UI responsive: ordinary edits, structural saves, imports,
  workspace operations, catalog publication and recovery never block the egui
  frame on storage or network I/O.
- Keep the server predictable under concurrent authenticated HTTP, WebSocket
  and CRDT work while preserving durability and authorization boundaries.
- Measure before optimizing, record the workload and environment with every
  number, and keep large benchmarks opt-in.
- Current posture:
  - Desktop local mode is in-process. Ordinary page and block writes use the
    bounded persistence worker.
  - The remote desktop client sends CRUD and CRDT work through a bounded
    worker; when the queue is full, CRDT updates wait in a pending queue
    instead of blocking the UI (spec-132, spec-141).
  - Workspace and collaboration snapshots are serialized as JSON in the JSON
    adapter. SQLite commits both in one transaction, normalizes pages and
    blocks into rows and stores page versions in `collab_versions`
    (spec-074, spec-133, spec-286).
  - Yrs CRDT covers page titles, block text and structure/properties/database
    row registers (spec-134, spec-135).
  - Typing sends only the transaction update and local mode persists through
    the debounced REST write; the sidebar/page are not rebuilt behind the icon
    picker (spec-141).
  - Comments build one cached projection per page/data revision; the editor
    highlight is an interval sweep, sidebar rows and picker filters are cached,
    and comment writes/uploads run on the worker (spec-182).
  - Comment anchors follow text edits through one character-delta mapping;
    focused block edits keep a block-sized undo patch, and the local desktop
    commit drains through a bounded background store worker (spec-183).
  - The Axum adapter runs the synchronous server in `spawn_blocking` behind one
    mutex. v1 and the heavy v2 GETs project and serialize from a versioned
    snapshot outside the lock; HTTP writes publish it. Writes still serialize
    (spec-143, spec-150, spec-151).
  - The in-memory request log is capped; resolved sessions are cached for 30 s
    (`spec-145`), so most requests do not touch the auth store.
  - SQLite updates one page row and one block row per edit and skips the
    position rewrite unless the order changed (spec-114, spec-116, spec-133).
  - The in-memory rate limiter purges expired windows at a bound; the shared
    limiter has a local contingency.
  - Webhook events queue in the persisted outbox and the worker sends outside
    the workspace lock (spec-117).
  - View/data-source queries materialize only the requested window (spec-118),
    and the renderer jumps to the visible block window through a height index
    (spec-119).

## 2. Performance budgets

- Use 0.1 ms p95 as a preview investigation threshold.
- Use 16.7 ms p95 for work prepared synchronously on the UI thread, based on a
  60 Hz frame's total time.
- Treat both as diagnostic triggers for repeated runs on the same machine;
  timing assertions stay out of the functional gate.
- Record both snapshot count and distinct page revisions in memory
  investigations so retention workloads are comparable.
- Before changing the persistence model, measure:
  1. workspace load time at 1k / 10k / 50k blocks;
  2. serialization and SQLite commit time for the same sizes;
  3. collaboration log growth and snapshot size;
  4. search latency for the same corpus;
  5. concurrent remote reads/writes through the Axum adapter;
  6. CRDT sync and projection under concurrent edits.

Record the numbers in the spec that changes the model. Do not optimize a
snapshot cost that has not been measured.

## 3. Methodology

Synthetic fixtures use local workspaces with no external services or desktop
rendering unless a benchmark states otherwise. Release measurements use one
test thread and report latency and allocated/retained bytes separately.

```powershell
$env:ION_OF_NOTES_PERF = '1'
cargo test --locked --release --no-default-features --test perf -- --nocapture --test-threads=1
```

Debug/test-profile baselines and contention runs use:

```powershell
$env:ION_OF_NOTES_PERF='1'
$env:ION_OF_NOTES_LOAD='1'
cargo test --locked --test perf --test load -- --nocapture --test-threads=1
```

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
boundary. The metrics endpoint exposes operational counters and gauges for
requests, pages, blocks, members, versions, sync, logs and persistence
failures.

## 4. Current results

### 4.1 Release editing and history baseline (spec-267, commit `bcc28d9`)

The baseline uses Rust 1.99.1 on Windows NT 10.0.26300 with an Intel CPU
(family 6, model 154). These fixtures contain synthetic blocks and use no
external services or desktop rendering.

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

### 4.2 Block-level snapshot sharing (spec-268, commit `6bec57c`)

The same release workload after introducing copy-on-write block payloads gave
the following comparisons. A page still copies its vector of block handles on
the first write.

| Blocks in one page | First edit p95 before | First edit p95 after | Allocated bytes p95 before | Allocated bytes p95 after |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 27.1 µs | 2.4 µs | 61,803 | 2,094 |
| 5,000 | 4.55 ms | 31.2 µs | 3,122,903 | 41,294 |
| 50,000 | 24.33 ms | 0.83 ms | 31,572,903 | 401,294 |

Thirty-two edited workspace snapshots retained 1,356,336 B, down from
99,967,824 B. The 50,000-block steady write was 0.7 µs at p95. The
single-sample 50,000-block workspace serialization and deserialization were
slower in this run, at 44.9 ms and 159.1 ms respectively, versus 31.7 ms and
111.8 ms in the baseline. Encoded sizes stayed the same. History retained the
same byte count and is measured separately.

### 4.3 Deferred page history encoding (spec-269, commit `c53b769`)

In the same release harness, history append dropped from 4.91 ms to 1.0 µs at
p95 and requested 1,877 B at p95 instead of 8,390,349 B. Thirty-two distinct
revisions retained 1,317,708 B before encoding and 108,599,918 B after every
entry was encoded and cached. The earlier representation retained 134,223,776 B
immediately after recording the same revisions.

The first full encoding of all 32 newly recorded revisions took 310.6 ms.
Re-encoding with the snapshot strings cached took 166.9 ms, compared with
160.1 ms in the prior run, when the strings were already produced by append.
Encoded history size remained 120,728,119 B. The current encoding format still
writes the full history document, so the cold cost moves to the first
serialization. This case is distinct from appending a revision.

### 4.4 Concurrent editing over HTTP and SQLite (spec-270, commit `f45d07e`)

The release command also starts an Axum loopback listener with a temporary
SQLite database. Two Yrs clients write to the same block while two readers
alternate between a page, the workspace page list and a page's eight seeded
versions. The workspace has 50 pages with 200 blocks each.

| Request | Samples | p50 | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| CRDT update | 32 | 34.56 ms | 43.17 ms | 43.70 ms |
| Read page | 24 | 2.10 ms | 38.52 ms | 40.75 ms |
| List pages | 24 | 0.62 ms | 42.05 ms | 44.30 ms |
| Read history | 24 | 29.32 ms | 58.14 ms | 63.34 ms |

All edit markers remained visible through the API and the reopened SQLite
store. This is a single-process loopback workload using HTTP CRDT requests.
WebSocket fan-out, network latency and multi-instance operation are outside
the measured workload.

### 4.5 Real save-path history persistence (spec-285, commit `b589b74`)

`perf_history_persistence_save_path` saves 32 distinct revisions of a
5,000-block page through `WorkspaceServer::persist` with the JSON and SQLite
adapters. It reports cold/warm latency and retained bytes separately from
append.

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

This was a single release run on the Windows host. Cold and warm JSON saves
include the workspace document, and SQLite saves included the normalized
workspace rows plus the single collaboration JSON column.

### 4.6 Incremental SQLite history versions (spec-286, commit `cd4dce7`)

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

### 4.7 One-page save by retained history size (spec-295)

The harness in `tests/perf.rs` commits 20 small text edits through SQLite's
one-page snapshot port. Each page has 16 blocks and 50 retained revisions.
The database is seeded before timing. One version is appended and one is
pruned per save. Reopening verifies the complete final workspace and history.

The release run on the same Windows host reported the following values.

| Retained revisions | Save p50 | Save p95 | Save p99 |
| ---: | ---: | ---: | ---: |
| 50 | 3.33 ms | 15.18 ms | 17.88 ms |
| 500 | 45.69 ms | 58.72 ms | 70.34 ms |
| 2,500 | 137.58 ms | 172.14 ms | 188.70 ms |
| 5,000 | 192.56 ms | 256.38 ms | 307.53 ms |

These diagnostic measurements used the unoptimized Rust test profile on the
Windows x64 host with 12 logical processors. The results summarize one run.

| Retained revisions | Save p50 | Save p95 | Save p99 |
| ---: | ---: | ---: | ---: |
| 50 | 3.21 ms | 3.86 ms | 3.92 ms |
| 500 | 11.84 ms | 13.42 ms | 13.87 ms |
| 2,500 | 42.65 ms | 45.81 ms | 53.51 ms |
| 5,000 | 95.31 ms | 112.46 ms | 127.66 ms |

Run with `ION_OF_NOTES_PERF=1 cargo test --release --no-default-features --test perf perf_sqlite_history_save_scaling -- --nocapture`.
Omit `--release` to reproduce the diagnostic profile. Twenty samples make p99
the maximum observed save. The workload varies page count and retained history
together, so it does not isolate every cost within the transaction.

### 4.8 Local JSON and SQLite comparison (spec-297)

Both series ran consecutively in one unoptimized test process on the same
Windows host. The JSON series uses the two desktop file adapters and includes
validation and replacement of the collaboration file and the whole workspace
file. SQLite uses its atomic page snapshot operation. Both reopen their stores
and verify the final workspace and history.

| Retained revisions | JSON p50 | JSON p95 | SQLite p50 | SQLite p95 |
| ---: | ---: | ---: | ---: | ---: |
| 50 | 70.41 ms | 92.69 ms | 3.00 ms | 4.08 ms |
| 500 | 552.86 ms | 761.67 ms | 10.38 ms | 18.60 ms |
| 2,500 | 1,031.66 ms | 3,100.13 ms | 39.86 ms | 46.45 ms |
| 5,000 | 2,085.90 ms | 6,680.38 ms | 73.83 ms | 80.10 ms |

Run with `ION_OF_NOTES_PERF=1 cargo test --no-default-features --test perf history_save_scaling -- --test-threads=1 --nocapture`.
The benchmark measures completion of local storage writes, outside the GUI,
without network latency or time spent waiting in the desktop save queue.
Run-to-run variation in the SQLite measurements is visible in section 4.7.
This synthetic evidence supports investigating the local desktop persistence
path before deciding whether to change its default format. A format change
requires compatibility and recovery validation with representative profiles.

### 4.9 Collaboration over loopback WebSocket and SQLite (spec-287)

Two authenticated editors sent concurrent Yrs diffs to a shared page or to
two different pages. The timed batch ends when the last connected subscriber
receives both updates. Each scenario also disconnects one subscriber and
checks that the two missed changes replay in order from its cursor. SQLite is
reopened to verify both editors' final text.

| Subscriber sockets | Same page p95 | Different pages p95 | Same page resume | Different pages resume |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 9.77 ms | 10.16 ms | 1.25 ms | 1.58 ms |
| 5 | 9.86 ms | 9.35 ms | 1.41 ms | 1.27 ms |
| 10 | 9.27 ms | 8.57 ms | 1.75 ms | 1.49 ms |
| 25 | 12.21 ms | 10.34 ms | 2.03 ms | 2.23 ms |

This Windows diagnostic run used 100 batches per scenario in the unoptimized
test profile. At 25 subscribers, live requested Rust allocation bytes rose from
7.63 to 7.78 MB during the same-page edits and from 7.66 to 7.84 MB for separate
pages. These are snapshots of the whole test process with active sockets. They
exclude operating-system buffers and do not establish how memory behaves over
long-running production sessions.

To run the same cases in PowerShell:

```powershell
$env:ION_OF_NOTES_PERF = '1'
$env:ION_OF_NOTES_WS_PERF_ROUNDS = '100'
cargo test --no-default-features --test perf perf_websocket_collaboration -- --nocapture
```

### 4.10 SQLite history deltas after a committed baseline (spec-296)

SQLite applies only appended and pruned history rows when the connection has
a verified previous snapshot. An external commit or a new connection triggers
full reconciliation. The delta is computed in memory from the submitted and
last acknowledged histories.

The same unoptimized spec-295 benchmark on Windows produced these p95s in
one run per revision. Each run used 20 timed saves per size.

| Retained revisions | Full reconciliation | Warm history delta |
| ---: | ---: | ---: |
| 50 | 4.71 ms | 12.34 ms |
| 500 | 16.02 ms | 8.61 ms |
| 2,500 | 59.92 ms | 17.98 ms |
| 5,000 | 108.55 ms | 22.54 ms |

The larger histories showed a substantial reduction. The 50-revision case
was slower in this pair of runs, so the measurements do not establish a
small-history speedup. The warm path still scans history in memory and
retains one shared baseline per writer connection.

### 4.11 Server lock hold during PostgreSQL worker coordination (spec-551)

`postgres_server_lock_hold_during_worker_coordination` wraps a PostgreSQL
cluster-attached `WorkspaceServer` in the same `Arc<Mutex<_>>` used by the web
adapter and measures how long the shared server lock is held while worker
coordination runs. Twenty healthy claim, renew and release cycles were sampled,
followed by one contended renewal (an independent connection held the lease row
lock) with a concurrent request-style waiter thread, and one contended release
under the same row lock. The run was the unoptimized test profile on the
Windows host against PostgreSQL 16.16.

| Operation (server lock held) | p50 | p95 |
| --- | ---: | ---: |
| Healthy claim | 8.31 ms | 16.22 ms |
| Healthy renew | 7.42 ms | 13.63 ms |
| Healthy release | 3.88 ms | 6.42 ms |
| Healthy claim+renew+release cycle | 20.13 ms | 31.56 ms |

| Contended operation | Measured server-lock hold / waiter block |
| --- | ---: |
| Renew waiting on locked lease row (lock released after ~100 ms) | 154.85 ms |
| Concurrent request waiting for the server mutex | 112.23 ms |
| Release cleanup with locked lease row | 13.27 ms |

These are diagnostic single-run values, not budgets or functional-gate
assertions. The original run showed that worker coordination ran under the
shared server mutex: healthy cycles cost tens of milliseconds of mutual
exclusion, and a blocked claim/renew could hold the mutex for the worker
operation timeout (up to 5 s) before bounded cleanup applied.

Spec 555 moved worker lease claim, renewal and release outside the shared
server mutex for the webhook, digest and browser-push workers by cloning the
`ClusterWiring` handles and calling the worker coordinator directly. The same
benchmark re-run after that change (unoptimized test profile, Windows host,
PostgreSQL 16.16) reported:

| Operation | Original run | After spec 555 |
| --- | ---: | ---: |
| Healthy claim+renew+release cycle p95 | 31.56 ms | 21.44 ms |
| Contended renewal duration (lease row locked) | 154.85 ms | 76.10 ms |
| Concurrent request waiter blocked on server mutex | 112.23 ms | 0.00 ms |
| Contended release cleanup | 13.27 ms | 13.57 ms |

The waiter now acquires the shared server mutex while worker renewal is still
blocked on the database row lock, so unrelated requests are no longer delayed
by worker lease coordination. Workspace mutations performed by workers still
use the existing workspace lease/guard path.

```powershell
$env:ION_OF_NOTES_POSTGRES_PERF = '1'
$env:ION_OF_NOTES_POSTGRES_PERF_SCENARIOS = 'worker_lock'
$env:ION_OF_NOTES_POSTGRES_TEST_URL = 'postgres://postgres:postgres@127.0.0.1:5432/postgres'
cargo test --locked --no-default-features --features postgres --test postgres_perf postgres_server_lock_hold_during_worker_coordination -- --nocapture --test-threads=1
```

## 5. Historical results

### 5.1 Baseline (spec-097, debug build, Windows)

| Blocks | Serialize | Deserialize | Search | CRDT sync | JSON |
| ------ | --------- | ----------- | ------ | --------- | ---- |
| 1k | 27 ms | 20 ms | 0.8 ms | 1.3 ms | 0.6 MiB |
| 10k | 268 ms | 184 ms | 6.1 ms | 0.9 ms | 6.2 MiB |
| 50k | 1272 ms | 899 ms | 29.6 ms | 1.0 ms | 31.1 MiB |

Run it with `ION_OF_NOTES_PERF=1 cargo test --no-default-features --test perf
-- --nocapture`. These are single-run debug indicators, not release budgets;
they show that whole-document serialization dominates at 50k blocks while
search and CRDT sync stay cheap.

### 5.2 Review baseline (spec-245)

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
read/write samples were 2.04 ms p50, 5.94 ms p95 and 882.65 ms maximum. This
run does not include HTTP transport, real store I/O or desktop frames. The
clone column measures allocation and copying before the write is queued.

### 5.3 Copy-on-write snapshots (spec-246)

The same opt-in test-profile workloads share immutable page data, the block
lookup and historical JSON bodies. The populated collaboration fixture holds
50 revisions of one 100-block page. The page-edit sample includes the cost of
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

### 5.4 First mutation and retained memory (spec-258, commit `93bf126`)

The opt-in performance suite includes a single-page workload with 100, 5,000
and 50,000 blocks. It retains the pre-edit workspace for each first write. The
steady series alternates two strings on an already detached page. The
allocator reports requested bytes, including new sizes on reallocations.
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

## 6. Known bottlenecks

- Whole-document workspace JSON serialization still dominates large synthetic
  workspaces; the latest release baseline is in section 4.1, with debug/test
  baselines in section 5.
- Page history still incurs a cold encoding cost on the first save after new
  revisions; SQLite writes only new version rows and warm persists improved,
  while the JSON adapter still serializes the full history document.
- SQLite cold history persist remains the largest write cost in the spec-285
  fixture even after incremental version rows.
- The single workspace mutex serializes writes; p95 mutex wait in the
  8-thread mixed workload stayed at 100 ns (write-coordination measurement in
  section 11), while p99 tail reflects the synchronous write itself.
- Awareness broadcasts build and deliver a full participant list per update.
- Snapshot publication shares the derived workspace index (`Arc`) and
  copy-on-write page/block state; it still clones the metadata vectors and the
  collaboration document when that version changes.
- The `bench_report` microbenchmark is scheduled weekly; the broad `tests/perf.rs`/`tests/load.rs` workloads remain opt-in locally.
- Large server/UI files remain candidates for responsibility-based splits when
  the owning feature next changes.

## 7. Future investigations

The 2026-11-12 pass removed the P0 frame-wide clone/diff, normalized emoji
filtering, indexed remote cursors by block and removed duplicate search-body
work (specs 101-104; see `docs/engineering/performance-improvements.md`). The items below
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
| Deep snapshot publication | Fixed: workspace index is an `Arc` shared by clones, collaboration `Arc` is reused on workspace-only writes, same-version republish is skipped (section 10). | Remaining metadata-vector/collab clones only if measurements show they matter. |
| Performance regression gate | Fixed: weekly/manual release benchmark uploads artifacts and compares p95 against `perf/baseline.json` (section 9). | Refresh the baseline deliberately when fixtures change. |
| Large server/UI files | `server.rs`, `sidebar.rs` and `icon_catalog.rs` still carry several responsibilities. | Split by responsibility only when the next feature touches them; see `docs/engineering/refactoring-roadmap.md`. |
| Comment frame cost | Fixed in spec-182: one cached projection, indexed grouping, interval sweep, cached excerpts and picker filters. | Add the comment benchmark to the opt-in perf harness when a realistic comment corpus exists. |
| Anchor rebasing / local write | Fixed in spec-183: one `TextEdit` mapping, block undo patches and a bounded background persistence worker. | Profile very large pages before considering an incremental store format. |
| Query-level database pagination | Fixed in spec-118: index selection plus `PageWindow` materializes only the requested slice. | Add keyset cursors on property values if cursor stability becomes a requirement. |
| Renderer height tree | Fixed in spec-119: a Fenwick tree renders only the visible window. | Add a variable-width cache if resizing becomes a measured bottleneck. |
| Three HTTP layers | Fixed in spec-120/spec-121/spec-378: one auth seam, `serve_on` uses Axum, and the legacy parser/formatter/serve_once were removed. | - |
| Emoji picker first-open scroll | Fixed in spec-156: font-stack crates are optimized in dev/test and the catalog warms in 48-glyph batches; the background renders normally again. | Measure a release `--screenshot` run after adding new emoji entries. |
| Typing pipeline | Fixed in spec-141: transaction-only CRDT updates, no per-key server persist, structural sync only on structural commands, grouped undo snapshots. | Measure p50/p95 of `CrdtSession::local_text` and `commit_edits` at 1 KB/20 KB/100 KB texts. |
| Background render behind overlays | Fixed in spec-141 for the icon picker (backdrop only). | Apply the same overlay rule to large dialogs if profiling shows it. |
| Workspace projection clone | Fixed in spec-141: the projection clones only authorized pages/resources. | Move to borrowed DTOs if allocation profiling shows it matters. |
| Snapshot cache invalidation | Fixed in spec-141: cache keyed by `workspace.version`; writes no longer clear it. | Replace the under-lock clone with an immutable `Arc` snapshot on write. |
| Request actor identity | Fixed in spec-142: member id from the session reaches writes, versions, comments and blocks. | Add the actor to webhook aggregates where they are not already covered. |
| Single-writer workspace mutex | Measured: 8-thread mixed read/block-patch p95 request 84 us (distinct pages) / 173 us (same page), p95 mutex wait 100 ns; keep the single ordered mutex (section 11). | Revisit only for multi-node or measured tail growth. |
| Block lookup index | Fixed in spec-144: derived map with verified fallback; refreshed on page changes, structural commands, server appends and CRDT projection. | Add an orphan/consistency check to the model test suite. |
| Session cache | Fixed in spec-145: 30 s TTL, 1024 entries, logout invalidation. | Move to a shared cache when multiple server instances must revoke across processes. |
| Patch-based undo | Fixed in spec-146: text-only frames record a page patch; structural frames keep a snapshot; undo/redo move the entry. | Move to per-block command patches if page-level patches show up in profiling. |
| Sidebar virtualization | Fixed in spec-147: flat rows painted only inside the clip rect; scroll range preserved. | Move to `show_rows` if the outer scroll area is split in a future redesign. |
| WebSocket query token | Fixed in spec-148: single-use 30 s ticket; `?token=` is rejected. | Keep proxies from logging `?ticket=` (it is single-use and short-lived). |
| Release checksums | Fixed in spec-149: a final job downloads both platforms and publishes `SHA256SUMS`. | Add Sigstore/cosign signing when keyless OIDC is available. |
| Incremental JSON history | SQLite now stores versions in rows (spec-286); the JSON adapter still writes the full history document. | Decide whether JSON/profile scale or an incremental format is required before changing it. |

Recommended next collaborative benchmark matrix (controlled test
environment, recorded with commit, configuration and concurrency):

| Scenario | Objective |
| --- | --- |
| 1, 5, 10 and 25 clients | Gradual scalability |
| Edits on different pages | Global contention |
| Edits on the same page | Convergence cost |
| Extensive history | Serialization cost |
| Active WebSocket | Realtime propagation |
| Slow SQLite storage | Persistence pressure |
| Simultaneous reconnect | Session recovery |
| Extended run | Memory growth |

## 8. Out of scope

- Replacing SQLite with PostgreSQL (available as an optional adapter, spec-137).
- Full CRDT coverage for every workspace object.
- Multi-node rate limiting beyond the shared SQLite/Redis limiter.
- Multi-node realtime fan-out while the WebSocket hub remains per process.
- Optimizing structures without a measured workload and recorded baseline.

## 9. Scheduled benchmark artifacts (spec-369)

The weekly/manual `.github/workflows/performance.yml` runs the release `tests/bench_report.rs` opt-in benchmark on `ubuntu-24.04` and uploads `target/bench/artifact.json` (schema 1: commit, Rust version, OS/arch, profile, CPU, threads, fixture, timestamp and per-scenario p50/p95/samples/bytes). Baselines are keyed per environment class (`BenchmarkArtifact::environment_key()` combines schema, OS/arch, profile, CPU model and logical threads). The workflow restores and saves a matching runner-image baseline through `target/bench/baseline.json`; when no baseline exists it bootstraps one from the current artifact (recording the real `GITHUB_SHA` commit and environment), and `workflow_dispatch` can request a fresh baseline. A different schema/profile/OS/CPU/threads is rejected as incompatible unless explicitly approved, so a Windows developer artifact is never compared to Ubuntu CI. Per-scenario `bytes` are compared with the explicit `ION_OF_NOTES_BENCH_MAX_BYTES_REGRESSION` budget (workflow: 10%) and reported separately from p95 latency regressions. The repository baseline `perf/baseline.json` records a real commit and host environment; refresh it only on a matching host with `GITHUB_SHA=<commit> ION_OF_NOTES_BENCH=1 ION_OF_NOTES_BENCH_OUT=perf/baseline.json cargo test --locked --release --no-default-features --test bench_report -- --nocapture --test-threads=1`. Local comparison: set `ION_OF_NOTES_BENCH_CURRENT=<artifact>` and run `cargo test --release --no-default-features --test bench_compare -- --nocapture`. The default PR gate does not run timing assertions.

Spec 391 separates the comparison into coverage, compatibility and latency results. Spec 419 adds environment compatibility (schema, OS, profile, CPU, threads) with explicit environment approval, per-scenario bytes budgets/regressions, environment-keyed baseline records and matching runner-image CI baseline caching/bootstrap. A baseline scenario missing from the current artifact fails coverage; a new scenario requests a baseline classification (`needs_baseline`); duplicate names, changed units and changed fixtures (unless approved explicitly) are incompatible and fail; too few samples or invalid measurements are inconclusive; only comparable scenarios are judged against the p95 budget. The opt-in gate prints every category and fails unless the overall status is `pass`. The default test invocation still skips when `ION_OF_NOTES_BENCH_CURRENT` is absent, so a green ordinary suite alone does not prove the comparison ran. Refresh locally with `ION_OF_NOTES_BENCH=1 ION_OF_NOTES_BENCH_OUT=perf/baseline.json cargo test --locked --release --no-default-features --test bench_report -- --nocapture --test-threads=1` and include the measured host/commit in the change. The heavy job is not part of per-PR CI.

R8-10 reassessment (spec 467): the workflow cache key identifies the runner-image family (`benchmark-baseline-ubuntu-24.04-x64-`) while the comparator validates the full environment class (schema, profile, OS/CPU/threads and fixture). A runner hardware or image change is deliberately a fail-closed incompatibility, not a silent comparison; rerun with `refresh_baseline=true` to bootstrap a matching baseline. R8-12 reassessment: `tests/release.rs` verifies marker-required bundles, exclusive staging and refusal/preservation of an existing interrupted destination; external process kills leave the same incomplete staging/destination boundaries rather than overwriting a target.


## 10. Snapshot publication (spec-372)

Published `WorkspaceSnapshot` values are immutable `Arc` pairs. Workspace pages are copy-on-write (`Page` wraps an `Arc`), block payloads and history snapshots are shared arcs, the derived workspace index is an `Arc` shared by workspace clones until a structural mutation (`Arc::make_mut`), and only metadata handles are collected. `tests/snapshot_publication.rs` verifies a published snapshot remains unchanged after a later page edit, repeated reads share the same `Arc` pointers, workspace-only changes reuse the collaboration `Arc`, and unchanged version pairs are not republished.

Opt-in `ION_OF_NOTES_PERF=1 cargo test --locked --release --no-default-features --test perf perf_harness_reports_load_search_and_crdt -- --nocapture` measures publication over 25 samples (local Windows x86_64 release, Intel 12-thread host, 2026-12-19; shared `Arc` index):

| Fixture | Before p95 (us) | After p95 (us) | Before bytes p95 | After bytes p95 |
| --- | --- | --- | --- | --- |
| 100 pages x 10 blocks | 31.1 | 3.3 | 10,000 | 1,860 |
| 1,000 pages x 10 blocks | 158.8 | 11.2 | 116,560 | 9,060 |
| 1,000 pages + 50 history revisions | 129.6 | 26.6 | 125,134 | 17,634 |

The remaining published-state cost is the metadata vectors (page handles, comments, settings, uploads) and the collaboration document when its version changes; page/block/history payloads are already shared.


## 11. Write coordination decision (spec-373)

Decision: keep the single ordered server mutex for single-node operation and reduce write-path allocation instead of introducing a writer actor or per-workspace lock split. Publication now skips re-publishing unchanged version pairs, reuses the published collaboration `Arc` when only workspace state changed, and shares the derived workspace index `Arc` across clones (section 10). Evidence from the opt-in 8-thread mixed workload (`ION_OF_NOTES_WRITE_BENCH=1 cargo test --locked --release --no-default-features --test write_coordination -- --nocapture --test-threads=1`, 500 pages x 10 blocks, 200 reads + 200 per-block v2 PATCH writes, local Windows x86_64 12-thread release, 2026-12-19):

| Scenario | Request p50 | Request p95 | Request p99 | Mutex wait p95 | Mutex wait p99 |
| --- | --- | --- | --- | --- | --- |
| 8 threads on distinct pages | 68.4 us | 84.4 us | 10.41 ms | 100 ns | 10.34 ms |
| 8 threads on one page | 72.3 us | 172.6 us | 11.22 ms | 100 ns | 11.04 ms |

Median and p95 mutex wait is effectively zero; the p99 tail comes from the synchronous write/handler work itself, not lock convoying. Splitting locks or adding a writer actor would add ordering/persistence complexity without measured p95 benefit, so the decision is to revisit only if measurements show tail contention or multi-node coordination is designed.

Spec 392 extends the same opt-in harness to record each operation's request, mutex wait and lock hold together, report the p50/p95/p99/maximum per operation family and count tail overlap between those dimensions. The scenarios are mixed distinct/same-page reads and writes, sustained distinct-page traffic, writes with snapshots disabled/enabled, a 2 ms delayed workspace store, 4 MiB video uploads, authenticated reads and writes that queue webhook outbox events. Benchmark servers use the Business plan with explicit high rate limits so admission limits do not masquerade as lock contention. A debug-profile smoke run verified all scenario categories and correlation fields; the figures are not a release baseline, and a release rerun on the documented host is still required before using them for an architectural decision. Run it with `ION_OF_NOTES_WRITE_BENCH=1 cargo test --locked --release --no-default-features --test write_coordination -- --nocapture --test-threads=1`.

## 12. CRDT generation reconstruction matrix (spec 466)

`ION_OF_NOTES_PERF=1 cargo test --locked --no-default-features --test perf perf_crdt_generation_reconstruction_matrix -- --nocapture` measures authoritative replacement fingerprinting and generation reconstruction with allocator counts. The local dev-profile Windows x86_64 run on 2026-12-21 recorded:

| Scenario | Latency | Requested allocation bytes |
| --- | ---: | ---: |
| Small collaborative page | 1.3 ms | 181,710 |
| 5,000-block page | 342.3 ms | 93,001,693 |
| Large database page (1,000 rows) | 26.5 ms | 9,276,057 |
| 100 initialized documents workspace replacement | 44.5 ms | 9,334,982 |
| Reset recovery reconstruction (100 documents) | 40.5 ms | 9,341,442 |
| Repeated replacements p50 | 1.8 ms | first 362,811, last 500,691 |

These are dev-profile observations, not release budgets. The 5,000-block page dominates because generation construction copies and serializes the full document history and block snapshots; repeated replacements previously grew allocation as history accumulated. Fingerprint traversal and sorting remain correctness-first; any optimization should compare against this matrix and a release host baseline.

Spec 504 makes authoritative replacement delta-only (unchanged title/text/structure/properties/rows are not removed and reinserted into the new generation). Re-run on the same debug host on 2026-12-22:

| Operation | Before | After |
| --- | ---: | ---: |
| Small page | 11.4 ms / 181,710 B | 4.4 ms / 158,531 B |
| 5,000-block page | 1,041.2 ms / 93,001,693 B | 944.4 ms / 78,483,744 B |
| 1,000-row database page | 76.3 ms / 9,276,057 B | 71.8 ms / 8,035,209 B |
| 100 initialized documents | 125.4 ms / 9,334,982 B | 113.7 ms / 8,305,632 B |
| Reset recovery (100 documents) | 124.1 ms / 9,341,442 B | 114.1 ms / 8,074,902 B |
| Repeated replacements p50 / alloc growth | 6.5 ms / 362,811 -> 501,267 B | 4.0 ms / 310,274 -> 317,970 B |

Repeated authoritative replacements now stay nearly flat (7.7 KB allocation growth over 10 revisions instead of 138 KB); copying one 5,000-block generation document still costs ~0.9 s / 78 MB in debug because old Yrs state is encoded/decoded into the new document.

## 13. Media range seeking and allocation matrix (spec 469)

`ION_OF_NOTES_PERF=1 cargo test --locked --no-default-features --test perf perf_media_range_reads_matrix -- --nocapture` measures end-to-end `/api/v2/media/blob/{id}` range requests against a 50 MiB stored object through a counting content store. The dev-profile Windows x86_64 run on 2026-12-21 recorded:

| Requested range | Latency p50 | Allocated bytes | Range bytes read | Full-object reads |
| --- | ---: | ---: | ---: | ---: |
| 64 KiB | 0.54 ms | 72,328 | 65,536 | 0 |
| 1 MiB | 0.79 ms | 1,054,889 | 1,048,576 | 0 |
| 5 MiB | 2.34 ms | 5,249,193 | 5,242,880 | 0 |
| 50 MiB | 14.92 ms | 52,435,141 | 52,428,800 | 0 |

Allocation scales with the requested slice rather than the complete object. The deterministic lock-release/contention fixture lives in `tests/web.rs` (`media_video_range_reads_are_bounded_and_release_the_server_lock`): a blocked range read does not prevent a concurrent authenticated workspace request from completing.


## 14. PostgreSQL write/read amplification matrix (spec 495)

`tests/postgres_perf.rs` (opt-in with `ION_OF_NOTES_POSTGRES_PERF=1`, a
disposable `ION_OF_NOTES_POSTGRES_TEST_URL` and
`ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`) measures scoped page-title edits,
scoped block edits, full workspace replacement and coherent snapshot reads
across 10/100/1,000/5,000-page fixtures plus a collaboration-heavy case. Each
operation reports latency, allocator bytes, WAL bytes, database-size delta,
row inserts/updates/deletes, seq/idx scans and heap blocks.

Debug-profile Windows run on 2026-12-21 against PostgreSQL 16 (spec 495):

| Scenario | Operation | Duration | Alloc bytes | Heap blocks | Rows ins/upd/del |
| --- | --- | ---: | ---: | ---: | ---: |
| 10p/100b | scoped_page_title | 21.81 ms | 90,980 | 20 | 1/3/0 |
| 10p/100b | scoped_block_edit | 108.85 ms | 36,635 | 26 | 1/3/0 |
| 10p/100b | full_workspace_replace | 44.10 ms | 603,269 | 31 | 1/3/0 |
| 10p/100b | load_cluster_snapshot | 28.19 ms | 607,385 | 15 | 0/0/0 |
| 100p/5,000b | scoped_page_title | 20.07 ms | 322,844 | 27 | 1/3/0 |
| 100p/5,000b | scoped_block_edit | 28.43 ms | 36,979 | 27 | 1/3/0 |
| 100p/5,000b | full_workspace_replace | 349.43 ms | 28,799,676 | 526 | 1/3/0 |
| 100p/5,000b | load_cluster_snapshot | 245.21 ms | 28,837,957 | 510 | 0/0/0 |
| 1,000p/50,000b | scoped_page_title | 21.14 ms | 314,617 | 27 | 1/3/0 |
| 1,000p/50,000b | scoped_block_edit | 20.26 ms | 37,003 | 27 | 1/3/0 |
| 1,000p/50,000b | full_workspace_replace | 3,134.60 ms | 280,631,852 | 5,079 | 1/3/0 |
| 1,000p/50,000b | load_cluster_snapshot | 2,939.24 ms | 284,986,533 | 5,063 | 0/0/0 |

Scoped page/block writes stay flat (~20 ms, ~37-323 KB allocation, <=27 heap
blocks) from 100 to 50,000 blocks while full replace and snapshot read scale
linearly to ~3 s, ~285 MB and ~5,000 heap blocks at 50,000 blocks.

Specs 499/500 extend the matrix with `structural_page_create` and optimize
structural page/block writes plus collaboration history validation. Before
spec 500, `collab_heavy` (100 pages/5,000 blocks + 800 history revisions) moved
~105 MB and ~160 ms on every scalar edit because all retained snapshots were
transferred/parsed; schema v11 stores a per-version SHA-256 digest and writes
compare metadata + digest (SQL fallback for NULL hashes written by old nodes).
Debug-profile Windows run on 2026-12-21/22 against PostgreSQL 16 after specs 499/500:

| `collab_heavy` operation | Duration | Alloc bytes | Heap blocks |
| --- | ---: | ---: | ---: |
| scoped_page_title | 24.82 ms | 1,360,640 | 45 |
| scoped_block_edit | 25.15 ms | 1,091,572 | 45 |
| structural_page_create | 29.85 ms | 1,389,526 | 50 |
| full_workspace_replace | 350.90 ms | 29,837,472 | 544 |
| load_cluster_snapshot | 257.55 ms | 135,010,292 | 528 |

Structural page creation/removal/restore uses copy-on-write page handles
(`Workspace::changes_since`, `ClusterWriteScope::Pages`) so unchanged pages stay
shared and only changed/removed page rows are persisted. Explicit full-scope
replacement stages desired rows through COPY and diffs server-side (spec 503),
so existing JSON no longer crosses the client connection; desired rows are
still serialized into staging tables.

Original release-profile `very_large` run (spec 502, 5,000 pages / 250,000
blocks): total 687.02 s, fixture seed ~680 s, full_workspace_replace
1,873.09 ms / 1,405,247,002 B, load_cluster_snapshot 2,198.81 ms /
1,458,526,141 B. Spec 503 corrected the attribution and the cost: most of the
setup time came from the benchmark fixture's quadratic `Workspace::add_page`
loop (rebuilding the derived index for every page), combined with row-by-row
snapshot inserts. The fixture now assigns pages directly and calls
`blocks_changed()` once; snapshot writes stage rows through PostgreSQL COPY,
diff server-side without transferring existing JSON, and serialize stored
blocks through a borrowed projection.

Release-profile `very_large` after spec 503 (Windows x86_64 PostgreSQL 16,
2026-12-22):

| `very_large` operation | Duration | Alloc bytes | Heap blocks |
| --- | ---: | ---: | ---: |
| combined fixture seed | 10,852.69 ms | — | — |
| scoped_page_title | 33.99 ms | 277,405 | 28 |
| scoped_block_edit | 18.92 ms | 36,373 | 27 |
| full_workspace_replace | 5,663.89 ms | 189,445,569 | 50,611 |
| load_cluster_snapshot | 2,680.14 ms | 1,470,377,669 | 25,299 |
| structural_page_create | 33.95 ms | 291,137 | 31 |

Total test time fell from 687.02 s to 28.75 s (repeat direct-binary run 27.06
s). Full replacement allocation fell 7.4x (1.405 GB -> 189.4 MB); the explicit
`ClusterWriteScope::Full` wall time is still 5.7 s because all desired rows are
serialized/staged, while normal server replacements resolve to page diffs and
scoped/structural writes stay flat. Debug `large` (1,000p/50,000b) full
replacement allocation fell from 280.6 MB (spec 495) to 43.5 MB.

## 15. CRDT generation encoding and hydration matrix (spec 500, corrected spec 504)

`ION_OF_NOTES_POSTGRES_PERF=1 ION_OF_NOTES_POSTGRES_TEST_URL=...
ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=crdt_10_pages,crdt_100_pages,crdt_large_page
cargo test --locked --no-default-features --features postgres --test
postgres_perf postgres_crdt_encoding_and_hydration_matrix -- --nocapture
--test-threads=1` separates Yrs generation encoding/decoding from PostgreSQL
document hydration. The original fixture accidentally started
`workspace_fixture(pages, pages * blocks_per_page)` even though the helper's
second argument is blocks per page, so `crdt_100_pages` measured 100 pages x
5,000 blocks (500,000 blocks) instead of 100 x 50 and reported 403 MB state.
Spec 504 fixes the argument and asserts the exact block count. Corrected
debug-profile Windows run on 2026-12-22:

| Scenario | Documents | Encoded bytes | Encode all | Decode all | Hydrate all | Hydrate one |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 pages x 10 blocks | 10 | 76,960 | 0.25 ms / 168,380 B | 1.68 ms / 251,352 B | 2.45 ms / 237,824 B | 1.37 ms / 17,461 B |
| 100 pages x 50 blocks | 100 | 3,917,185 | 14.12 ms / 13,216,690 B | 102.66 ms / 11,236,100 B | 13.60 ms / 14,742,112 B | 1.82 ms / 163,293 B |
| 1 page x 5,000 blocks | 1 | 4,001,707 | 10.62 ms / 8,468,902 B | 95.90 ms / 11,840,272 B | 28.25 ms / 12,383,997 B | 13.68 ms / 12,383,680 B |

Yrs state encoding is ~0.8 KB per block (dominated by per-block Yrs operations
plus structure JSON), not 4 MB per 50-block page; PostgreSQL
`cluster_crdt_documents` hydration reads exactly the stored bytes with index
scans and no WAL/database growth. Repeated authoritative replacements now
append only changed content (spec 504), so generation history growth is bounded
by actual edits; the spec 563 checkpoint design records a new baseline and
resets stale clients when retained history exceeds the configured operation
budget while preserving authoritative replacement convergence.


## 16. Complete clustered request path (specs 510-511)

`ION_OF_NOTES_POSTGRES_PERF=1 ION_OF_NOTES_POSTGRES_TEST_URL=...
ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1
ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=clustered_small,clustered_typical
cargo test --locked --no-default-features --features postgres --test
postgres_perf postgres_clustered_request_path_matrix -- --exact --nocapture
--test-threads=1` measures complete `WorkspaceServer::handle` requests with
real PostgreSQL coordination adapters (sequential PATCH, alternating A/B PATCH,
page GET and clustered CRDT update) on top of the scoped persistence work.

Debug-profile Windows/PostgreSQL 16, 2026-12-27, clustered_typical
(100 pages/5,000 blocks):

| Operation | Before (spec 510) | After revision-aware reuse (spec 511) | After page-marker deltas (spec 559) |
| --- | ---: | ---: | ---: |
| Sequential PATCH p50 / p95 / avg alloc | 357.04 ms / 586.43 ms / 30,244,355 B | 57.79 ms / - / 819,264 B | 80.58 ms / 116.97 ms / 826,887 B |
| Alternating A/B PATCH p50 / p95 / avg alloc | 614.81 ms / 2,955.00 ms / 85,383,747 B | 336.10 ms / 439.70 ms / 29,244,026 B | 112.42 ms / 147.27 ms / 7,168,797 B |
| Warm GET p50 / p95 / avg alloc | 339.40 ms / 429.08 ms / 35,106,345 B | 15.46 ms / 374.31 ms / 3,331,313 B | 16.95 ms / 30.70 ms / 155,122 B |
| Peer-invalidated GET p50 / p95 / avg alloc | full reload | 374.31 ms p95 first read | 71.37 ms / 114.98 ms / 7,993,498 B |
| Cold GET p50 / p95 / avg alloc | - | - | 365.12 ms / 404.35 ms / 29,116,482 B |
| Recovery GET p50 / p95 / avg alloc | - | - | 375.12 ms / 634.85 ms / 35,605,730 B |
| Incremental CRDT update p50 / p95 / avg alloc | 418.08 ms / 558.32 ms / 34,460,310 B | 65.57 ms / 116.21 ms / 2,675,256 B | 87.65 ms / 137.39 ms / 2,028,567 B |
| Full-state CRDT update p50 / p95 / avg alloc | - | - | 68.94 ms / 81.90 ms / 2,899,673 B |

The spec 559 rerun separates peer-invalidated reads from cold and recovery
loads: peer-invalidated reads used 20 page deltas and zero full snapshot loads
(7.99 MB average allocation versus a complete ~29-35 MB coherent snapshot).
Cold and mandatory-recovery reads still load one complete snapshot by design.
The alternating write p50 fell 336.10 ms -> 112.42 ms and average allocation
29.24 MB -> 7.17 MB. Small-scenario rerun (`clustered_small`, 10 pages/100
blocks) likewise recorded zero full loads and 20 delta loads for
peer-invalidated reads. Values are single diagnostic runs on the same debug
host and include run-to-run noise; section 21 records the latest captured runs.

## 17. Publication identity retention cleanup (spec 512)

Schema v14 adds `cluster_event_publications_retention (workspace_id,
recorded_at_ms)`. Regression inserts 1,500 expired identities plus a pending
identity, verifies the cleanup predicate can use the index (EXPLAIN with
`enable_seqscan = off`), and prunes 1,500 expired rows in 1,000-row batches
while protecting the pending identity. This is an integration/plan check, not a
production volume throughput benchmark.

## 18. COPY staging phase breakdown (spec 513)

Debug large (1,000p/50,000b) temporary instrumentation (removed after the run):

| Phase | Fixture seed | Full replacement |
| --- | ---: | ---: |
| Temporary table DDL | 4.1 ms | 4.5 ms |
| Pages COPY | 30.5 ms | 43.2 ms |
| Blocks serialize + COPY | 3,488.0 ms | 3,323.8 ms |
| Upsert pages | 18.6 ms | 4.4 ms |
| Upsert blocks | 958.0 ms | 122.5 ms |
| Delete pages / blocks | 29.3 ms | 29.3 ms |
| Total in `write_all_pages` | 4,528.5 ms | 3,523.0 ms |

Block serialization + COPY was ~94% of full-scope replacement; the allocation
win was kept. Spec 559 closed this follow-up with baseline-aware full-scope
staging by passing the persisted workspace
baseline to full-scope writes: unchanged copy-on-write blocks stage `NULL` JSON
and PostgreSQL joins their existing rows, while changed/new blocks serialize
once. The phase table above remains the historical pre-optimization breakdown;
the rerun results are in section 21.

## 19. CRDT long-lived workload matrix (spec 514)

`ION_OF_NOTES_PERF=1 cargo test --locked --no-default-features --test perf
perf_crdt_long_lived_workload_matrix -- --exact --nocapture` (debug Windows
x86_64, 2026-12-27) records: 16 alternating edits/replacements on a 20-block page
state 15,486 -> 17,418 B, replacement p50 4.41 ms/p95 5.25 ms, allocation
316,891 -> 420,861 B; returning client 3,357 B diff/1.0 ms; four simultaneous
clients 1.1 ms/344,733 B; nested 32x2 blocks + 48 properties state 80,689 B
(sync 16.7 ms, reseed 20.4 ms); deleted block history 17,418 -> 6,946 B.
Spec 559 removed the remaining full-history copy: existing generation documents
now apply replacements in place under their own client id and monotonic clock,
while only a lazily seeded document that a client observed transitions once to
a fresh generation id. Spec 563 closes the retained-history boundary with
deterministic compact checkpoints, generation metadata, reset broadcasts and
stale-update rejection; history is bounded by the configurable operation budget
(default 4,096 operations since the last checkpoint). See section 21 for the
rerun matrix.

## 20. Equivalent clustered workloads and nearest-rank percentiles (specs 532-535)

The clustered request matrix now separates workloads by projection state and
asserts fixture, final content and snapshot-load counts. Debug-profile Windows
x86_64/PostgreSQL 16.16 run on 2026-12-27, `clustered_small` (10 pages/100
blocks), 20 samples per workload (40 alternating write samples; nearest-rank
percentiles):

| Workload | p50 | p95 | Avg alloc | Projection loads | Notes |
| --- | ---: | ---: | ---: | ---: | --- |
| Warm GET | 16.62 ms | 23.22 ms | 39,409 B | 0 | reuse current projection |
| Cold GET | 32.70 ms | 36.03 ms | 684,460 B | 20 (1 per node) | fresh node full load |
| Peer-invalidated GET | 30.46 ms | 33.44 ms | 1,890,917 B | 20 (1 per read) | peer write forces reload |
| Failed-write recovery GET | 26.46 ms | 39.55 ms | 1,891,740 B | 20 (1 per recovery) | failed write then mandatory reload |
| Sequential PATCH | 55.53 ms | 59.04 ms | 242,397 B | 0 | same-node writes |
| Alternating A/B PATCH | 67.28 ms | 76.15 ms | 1,877,245 B | one per switch | peer revision invalidation |
| Incremental CRDT update | 59.41 ms | 65.61 ms | 439,413 B | - | 28 B avg update payload |
| Full-state CRDT update | 61.12 ms | 68.82 ms | 658,824 B | - | 7,880 B avg update payload |

The clustered CRDT incremental workload encodes against the client's previous
state vector; full-state updates remain separately labeled and visibly carry the
complete document payload. The matrix asserts exact page/block cardinality,
committed page titles, exact final stored/projected CRDT text and zero/one
projection-load counts per workload; p95 uses nearest-rank semantics on at
least 20 samples. Spec 559 extended the assertions to distinguish page-delta
loads from full snapshot loads; the rerun small/typical/large evidence is in
sections 16 and 21.

## 21. Performance residual reruns (specs 559-560)

All runs below used the unoptimized test profile on the Windows x86_64 host
against disposable PostgreSQL 16.16 on 2026-12-27 unless noted, with 20
samples per workload and nearest-rank percentiles.

### 21.1 Clustered request matrix with page-marker deltas

| Scenario | Metric | Rerun value |
| --- | --- | ---: |
| clustered_small (10 pages/100 blocks) | warm GET p50/p95, avg alloc | 28.82 ms / 35.31 ms, 39,609 B |
| clustered_small | warm GET full loads | 0 |
| clustered_small | cold GET p50/p95, avg alloc, full loads | 36.67 ms / 58.18 ms, 689,126 B, 20 |
| clustered_small | peer-invalidated GET p50/p95, avg alloc | 31.88 ms / 34.94 ms, 1,377,432 B |
| clustered_small | peer-invalidated full / delta loads | 0 / 20 |
| clustered_small | recovery GET p50/p95, avg alloc, full loads | 28.90 ms / 37.37 ms, 1,915,636 B, 20 |
| clustered_small | sequential PATCH p50/p95, avg alloc | 51.97 ms / 86.45 ms, 244,178 B |
| clustered_small | alternating PATCH p50/p95, avg alloc | 69.67 ms / 150.99 ms, 1,367,701 B |
| clustered_small | incremental CRDT update p50/p95, avg alloc, bytes | 59.50 ms / 69.38 ms, 442,287 B, 28 B |
| clustered_small | full-state CRDT update p50/p95, avg alloc, bytes | 61.72 ms / 94.29 ms, 659,926 B, 7,880 B |
| clustered_typical (100 pages/5,000 blocks) | warm GET p50/p95, avg alloc | 16.95 ms / 30.70 ms, 155,122 B |
| clustered_typical | warm GET full loads | 0 |
| clustered_typical | cold GET p50/p95, avg alloc, full loads | 365.12 ms / 404.35 ms, 29,116,482 B, 20 |
| clustered_typical | peer-invalidated GET p50/p95, avg alloc | 71.37 ms / 114.98 ms, 7,993,498 B |
| clustered_typical | peer-invalidated full / delta loads | 0 / 20 |
| clustered_typical | recovery GET p50/p95, avg alloc, full loads | 375.12 ms / 634.85 ms, 35,605,730 B, 20 |
| clustered_typical | sequential PATCH p50/p95, avg alloc | 80.58 ms / 116.97 ms, 826,887 B |
| clustered_typical | alternating PATCH p50/p95, avg alloc | 112.42 ms / 147.27 ms, 7,168,797 B |
| clustered_typical | incremental CRDT update p50/p95, avg alloc, bytes | 87.65 ms / 137.39 ms, 2,028,567 B, 28 B |
| clustered_typical | full-state CRDT update p50/p95, avg alloc, bytes | 68.94 ms / 81.90 ms, 2,899,673 B, 39,040 B |
| clustered_large (1,000 pages/50,000 blocks) | warm GET p50/p95, avg alloc | 19.64 ms / 21.63 ms, 154,708 B |
| clustered_large | warm GET full loads | 0 |
| clustered_large | cold GET p50/p95, avg alloc, full loads | 3,329.98 ms / 3,529.10 ms, 285,905,141 B, 20 |
| clustered_large | peer-invalidated GET p50/p95, avg alloc | 294.65 ms / 395.88 ms, 15,692,156 B |
| clustered_large | peer-invalidated full / delta loads | 0 / 20 |
| clustered_large | recovery GET p50/p95, avg alloc, full loads | 3,369.14 ms / 3,606.39 ms, 292,370,976 B, 20 |
| clustered_large | sequential PATCH p50/p95, avg alloc | 104.53 ms / 128.68 ms, 829,574 B |
| clustered_large | alternating PATCH p50/p95, avg alloc | 314.81 ms / 421.43 ms, 14,679,194 B |
| clustered_large | incremental CRDT update p50/p95, avg alloc, bytes | 129.62 ms / 183.25 ms, 8,736,277 B, 28 B |
| clustered_large | full-state CRDT update p50/p95, avg alloc, bytes | 145.82 ms / 249.35 ms, 9,579,216 B, 39,040 B |

Every rerun asserted exact fixture page/block cardinality, final projected
titles, final stored/projected CRDT text and the zero-one load counts. Page
deltas are used only when the adapter returns per-page markers; mandatory
recovery after failed writes intentionally clears the cache and performs a
complete coherent load. At 50,000 blocks, peer-invalidated reads allocate
15.69 MB and use 20 deltas with zero full loads, while cold or mandatory
recovery still allocates about 286-292 MB for one complete snapshot.

### 21.2 Amplification large with baseline COPY reuse

Debug-profile Windows/PostgreSQL 16.16, 2026-12-27, `large` (1,000 pages /
50,000 blocks), fixture seed 5,091.87 ms:

| Operation | Duration | Alloc bytes | WAL bytes | DB delta | Rows ins/upd/del | seq/idx scans | Heap blocks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| scoped_page_title | 41.03 ms | 284,747 | 3,128 | 32,768 | 1/3/0 | 3/13 | 31 |
| scoped_block_edit | 53.37 ms | 43,715 | 2,960 | 8,192 | 1/3/0 | 3/13 | 31 |
| full_workspace_replace | 426.93 ms | 11,644,472 | 37,664 | 8,192 | 1/3/0 | 7/12 | 10,143 |
| load_cluster_snapshot | 3,070.62 ms | 285,588,890 | 64 | 0 | 0/0/0 | 1/1,010 | 11,057 |
| structural_page_create | 47.39 ms | 322,943 | 4,480 | 0 | 4/2/0 | 3/17 | 35 |

The `large` full replacement now allocates 11.64 MB and takes 426.93 ms,
versus 280.63 MB / 3,134.60 ms in the spec 495 baseline and 43.5 MB after the
spec 503 COPY-staging allocation reduction. Unchanged copy-on-write blocks are
staged as `NULL` JSON and PostgreSQL joins their existing `workspace_blocks`
rows; changed/new blocks still serialize once. Scoped writes stay near
41-53 ms and snapshot hydration remains a full ~285 MB read by design.

### 21.3 CRDT generation matrix with in-place updates

The generation reconstruction matrix was rerun after in-place generation
updates replaced complete history copies:

| Operation | Before (spec 504) | After spec 559 |
| --- | ---: | ---: |
| Small page | 4.4 ms / 158,531 B | 4.9 ms / 45,688 B |
| 5,000-block page | 944.4 ms / 78,483,744 B | 401.4 ms / 20,809,421 B |
| 1,000-row database page | 71.8 ms / 8,035,209 B | 27.7 ms / 1,776,930 B |
| 100 initialized documents | 113.7 ms / 8,305,632 B | 39.6 ms / 2,438,232 B |
| Reset recovery (100 documents) | 114.1 ms / 8,074,902 B | 41.3 ms / 2,211,432 B |
| Repeated replacements p50 | 4.0 ms | 1.6 ms |
| Repeated replacement allocation first / last | 310,274 / 317,970 B | 85,783 / 85,825 B |

The 5,000-block page allocates 20.8 MB versus 78.5 MB before, and repeated
replacement allocation stays flat (42 B variation over the sampled revisions
versus 7.7 KB before). The small-page latency is effectively unchanged within
host noise while its allocation falls 3.5x. Structure serialization for
changed blocks and projection remain the residual cost, not generation history
copy. Spec 563 later added the explicit checkpoint generation/reset protocol:
stale clients discard retired documents and apply full checkpoint snapshots
whenever the retained-history operation budget is exceeded.


## E2EE catalog, device and history benchmark (spec 0662)

Opt-in harness:

```sh
ION_OF_NOTES_PERF=1 cargo test --offline --no-default-features --test e2ee_perf -- --nocapture
```

The harness builds 500 encrypted pages (4 blocks each, ~1.4 MiB plaintext),
64 enrolled devices with validated KeyPackages and 80 MLS transitions compacted
to the 64-transition retention window. It verifies round-trip correctness and
prints timings rather than making wall-clock assertions.

Recorded debug-profile measurement (2026-12-29, Linux, this repository):

| Workload | Result |
| --- | --- |
| Encrypt 500 pages | 315.8 ms |
| Encrypted catalog size | 2025.6 KiB (plaintext 1446.8 KiB) |
| Decrypt 500 pages | 271.4 ms |
| Incremental decrypt 10 changed pages | 5.3 ms |
| Enroll and validate 64 devices | 878.6 ms |
| Revalidate 64 KeyPackages | 785.3 ms |
| Compact 80→64 transitions | 0.0 ms |
| Round-trip 64-transition history | 0.5 ms (8,885 bytes) |

These numbers are debug-build context for relative regression checks, not a
release SLA.


## MLS checkpoint and lookup microbenchmark (spec 0708)

Opt-in harness:

```sh
ION_OF_NOTES_PERF_MLS_MIXED=1 cargo test --no-default-features --test e2ee_perf mls_mixed -- --nocapture
```

It models baseline checkpoint restore and replay of successful pages for
50/200/1000 groups at 0%, 10% and 50% page failures, printing elapsed time,
replay operations and peak RSS (`VmHWM` on Linux). A local debug run limited to
50 groups on 2026-12-30 measured:

| Failure rate | Duration | Replay operations | Peak RSS |
| ---: | ---: | ---: | ---: |
| 0% | 0.1 ms | 0 | 13,184 KiB |
| 10% | 873.8 ms | 135 | 14,588 KiB |
| 50% | 4300.4 ms | 325 | 14,640 KiB |

The 10/50% figures show restore-plus-replay growth; larger 200/1000-group
scenarios remain opt-in because the benchmark is intentionally diagnostic and
not part of the default gate.


## MLS sharing session refresh (spec 0723)

```sh
ION_OF_NOTES_PERF_MLS_SESSION=1 ION_OF_NOTES_PERF_MLS_SESSION_GROUPS=10 \
  cargo test --locked --no-default-features --test e2ee_sharing mls_session_refresh_benchmark -- --nocapture
```

The default catalog contains 50 groups. The timed interval covers
`SharingSession::refresh` through the in-process adapter, catalog reads,
delivery replay, decryption and the credential checkpoint. The adapter
normalizes the catalog response in every scenario. The fixture
simulates pruned history for known pages and verifies the resulting page and
issue sets. Group creation and checkpoint setup for each cold sample are
outside the interval. Each row discards one warm-up and summarizes 20
samples with nearest-rank percentiles. Warm samples reopen the healthy
catalog with the recipient's saved checkpoint.

The debug smoke run used 10 groups on Linux x86_64, Intel Core i5-12450H and
Rust 1.100.1. The command above reports the following service-level timings
in milliseconds.

| Catalog state | P50 | P95 |
| --- | ---: | ---: |
| Cold, healthy | 286.45 | 293.50 |
| Warm, healthy | 109.38 | 112.12 |
| Cold, 10% pruned | 448.61 | 454.76 |
| Cold, 50% pruned | 520.02 | 530.74 |

The timed adapter is in-process. The test is opt-in so the default suite
can skip the repeated MLS catalog setup. These observations cover the
10-group debug fixture.

## R29 revision, receipt and remote-edit traffic measurements (spec 0772)

Opt-in harness:

```sh
ION_OF_NOTES_PERF=1 ION_OF_NOTES_REVISION_PERF_SCENARIOS=100,1000 \
  cargo test --no-default-features --test revision_perf -- --nocapture
```

Local debug run on 2027-01-01 recorded:

| Workload | Result |
| --- | --- |
| 100-page snapshot digest | p50 3.13 ms, p95 3.81 ms |
| 100-page fingerprint | p50 0.80 ms, p95 1.09 ms |
| 1,000-page snapshot digest | p50 28.87 ms, p95 29.69 ms |
| 1,000-page fingerprint | p50 7.33 ms, p95 7.65 ms |
| Receipts 10 / 100 / 1,000 | 0.30 / 2.86 / 23.81 ms |
| Remote workspace traffic 10 KiB / 1 MiB / 10 MiB | 17,346 / 996,042 / 9,926,202-byte workspaces; page PATCH response 1,007 bytes, revision metadata 45 bytes |

The 10,000-page snapshot scenario remains available through the same
`ION_OF_NOTES_REVISION_PERF_SCENARIOS` variable and was not rerun in this
session. The remote-edit traffic table records the structural cost of the
current extra full-workspace confirmation fetch; moving revision metadata into
the mutation response remains the recommended follow-up.

## Release E2EE, AccessKit and MLS benchmark harness (spec 0773)

```sh
ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture
```

The harness supports configurable conflict blocks (`100/1000/5000`),
encrypted catalog pages (`50/200/500`), MLS groups (`50/200/1000`) and
AccessKit frame projection. A reduced release-profile smoke run on 2027-01-01
(`ION_OF_NOTES_RELEASE_PERF_BLOCKS=100`,
`ION_OF_NOTES_RELEASE_PERF_GROUPS=10`) measured 100-block conflict comparison
<0.01 ms, encrypted catalog 50/200/500 pages 0.29/1.13/2.34 ms encrypt and
0.41/1.64/2.57 ms decrypt, and 10 MLS groups 0.70 ms. Full default sizes and
the desktop AccessKit release run remain opt-in/unrun in this environment.


## R30 corrected benchmark results (spec 0792)

The methodology fixes in spec 0790 and the new 10k incremental mutation
benchmark in spec 0791 were executed at default sizes. The earlier spec 0772
table above is retained as historical context; its synthetic traffic and
receipt-count byte column are superseded by the measured values below.

Release harness (`ION_OF_NOTES_RELEASE_PERF=1 cargo test --release --features desktop --test release_perf -- --nocapture --test-threads=1`):

| Workload | Result |
| --- | --- |
| E2EE conflict controller 100 / 1,000 / 5,000 blocks | 100 / 1,000 / 5,000 conflicts, 0.10 / 0.45 / 2.51 ms; local draft retained |
| E2EE catalog 50 / 200 / 500 pages | encrypt 0.20 / 0.66 / 1.64 ms; decrypt 0.25 / 0.85 / 2.15 ms |
| MLS groups 50 / 200 / 1,000 | 4.16 / 14.15 / 95.28 ms |
| AccessKit 100 / 1,000 / 5,000 blocks (5 frames) | 130 / 1,030 / 5,030 nodes, 100 / 1,000 / 5,000 block nodes; 14.40 / 13.28 / 13.91 ms |
| Incremental mutation, 10,000 pages, 20 PATCHes, 1,060 request bytes | p50 11.797 ms, p95 12.039 ms; edit token and SQLite reopen verified |

Revision/traffic harness (`ION_OF_NOTES_PERF=1 cargo test --no-default-features --test revision_perf -- --nocapture --test-threads=1`, debug profile):

| Workload | Result |
| --- | --- |
| Snapshot digest 100 / 1,000 / 10,000 pages | p50 2.90 / 28.41 / 282.47 ms, p95 2.92 / 28.71 / 284.52 ms |
| Fingerprint 100 / 1,000 / 10,000 pages | p50 0.78 / 7.35 / 72.29 ms, p95 0.80 / 7.78 / 73.69 ms |
| Real SQLite receipts 10 / 100 / 1,000 | 0.90 / 4.69 / 47.73 ms; 2,240 / 22,490 / 225,890 serialized payload bytes |
| Real Axum traffic 10 KiB / 1 MiB / 10 MiB | workspace 17,431 / 996,127 / 9,877,039 bytes; PATCH request/response 1,020/1,060 bytes; confirmation 17,484 / 996,180 / 9,877,092 bytes; PATCH 3.45 / 30.72 / 277.17 ms; confirmation 1.53 / 22.70 / 209.33 ms |


## R32 confirmation validation and independent writers (spec 0836)

The release remote-save harness now validates incremental confirmation
reconstruct against a full workspace GET/digest each iteration, includes
simultaneous sibling-page edits and a multi-step structural batch (duplicate,
move, trash, restore) between confirmations, reports fallback rate and splits
serialization, PATCH, confirmation transfer and reconstruction timings with
p50/p95/p99. A reduced release-profile run on 2027-01-01 (200 pages, 3
mutations) recorded: confirmation 7,815 B vs workspace 207,592 B, fallback
rate 0, serialize p50 0.005 ms, PATCH p50 0.732 ms, confirmation p50 0.445 ms,
reconstruction p50 0.509 ms, full validation p50 2.401 ms, total p50/p95/p99
1.182 ms, and full equality passed after every mutation.

Opt-in independent-writer SQLite contention harness:

```sh
ION_OF_NOTES_INDEPENDENT_WRITER_PERF=1 ION_OF_NOTES_INDEPENDENT_WRITER_PAGES=20 \
ION_OF_NOTES_INDEPENDENT_WRITER_THREADS=4 ION_OF_NOTES_INDEPENDENT_WRITER_ITERATIONS=3 \
cargo test --no-default-features --test load independent_sqlite_servers_report_writer_contention -- --nocapture
```

It uses one independent `WorkspaceServer` + `SqliteStore` connection per
thread instead of sharing a mutex. The reduced debug run recorded 12 writes in
23.22 ms (516.7 writes/s), p50 1.863 ms, p95 8.000 ms, max 11.467 ms, with
per-thread durable titles verified after reopening SQLite.


## E2EE frame, accumulated confirmation and large subtree benchmarks (spec 0856)

`tests/release_perf.rs` now also covers three R33 workloads behind
`ION_OF_NOTES_RELEASE_PERF=1`:

- `release_e2ee_encrypted_editor_frame_benchmark` renders the real encrypted
  editor through `egui`/`eframe`, asserts every encrypted block is projected in
  the accessibility snapshot, and reports first-frame plus steady p50/p95/max
  frame times. Configure sizes with
  `ION_OF_NOTES_RELEASE_PERF_E2EE_FRAME_BLOCKS=100,250,500` (a single encrypted page request is bounded by the 500 KB JSON request limit).
- `release_accumulated_confirmation_benchmark` applies a configurable batch of
  remote page mutations before one incremental confirmation, verifies
  `reset_required = false`, changed-page cardinality and exact workspace
  reconstruction, and reports confirmation bytes versus full workspace bytes
  and timing. Configure with
  `ION_OF_NOTES_RELEASE_PERF_ACCUMULATED_PAGES` and
  `ION_OF_NOTES_RELEASE_PERF_ACCUMULATED_BATCHES`.
- `release_large_subtree_structural_benchmark` creates a configurable large
  subtree, exercises truncation/restoration/movement/deletion over real HTTP
  `RemoteRest`, checks affected ids and final workspace integrity, and reports
  each operation's milliseconds. Configure with
  `ION_OF_NOTES_RELEASE_PERF_SUBTREE_SIZES=100,500,1000`.

Reduced debug verification (10 encrypted blocks, 20 pages with 1/5 accumulated
mutations, 20-page subtree) and the full release matrix are recorded in specs
0856 and 0858.
