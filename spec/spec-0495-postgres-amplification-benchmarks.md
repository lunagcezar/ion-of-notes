# Spec 495 - PostgreSQL write, read and allocation amplification benchmark matrix

## Purpose and scope

Address the measurement requirement of R14-09 (roadmap proposal 495): before
and after introducing scoped cluster persistence (spec 493), quantify page/block
write amplification, WAL bytes, database growth, heap block touches, scan and
row-modification counts, latency and allocator bytes across representative
workspace sizes. The harness is opt-in because large fixtures and timing are
machine dependent and should not slow the default gate.

## Benchmark matrix

| Scenario | Pages | Blocks | Extra history |
| --- | ---: | ---: | --- |
| `small` | 10 | 100 | none |
| `typical` | 100 | 5,000 | none |
| `large` | 1,000 | 50,000 | none |
| `very_large` | 5,000 | 250,000 | none |
| `collab_heavy` | 100 | 5,000 | 8 collaboration versions per page |

Each scenario measures four operations:

1. `scoped_page_title` - title change with `ClusterWriteScope::Page`.
2. `scoped_block_edit` - one block text edit with `ClusterWriteScope::Block`.
3. `full_workspace_replace` - one title change through `ClusterWriteScope::Full`
   (conservative structural path).
4. `load_cluster_snapshot` - coherent workspace + collaboration read.

Recorded per operation: wall duration, allocator bytes requested, WAL bytes
from `pg_current_wal_lsn()` delta, database size delta, PostgreSQL
`n_tup_ins/n_tup_upd/n_tup_del`, `seq_scan`, `idx_scan` and heap blocks
(read+hit) across user tables. A fresh `PostgresStore` connection is opened for
each measured operation so the backend statistics flush before the monitoring
connection reads the delta.

## Acceptance criteria

- Test skips explicitly unless `ION_OF_NOTES_POSTGRES_PERF=1`; when enabled it
  requires a configured disposable PostgreSQL URL through the shared gate.
- Each scenario asserts data correctness after scoped page, scoped block, full
  write and coherent snapshot read, then prints a machine-readable line per
  operation.
- `ION_OF_NOTES_POSTGRES_PERF_SCENARIOS` can filter the matrix for quick runs.
- Results are recorded in `docs/engineering/performance-roadmap.md` with environment and
  date; timing assertions stay out of the functional gate.

## Implementation

`tests/postgres_perf.rs` defines the fixture builder, allocator byte counter,
PostgreSQL statistics/WAL/database-size readers, fresh-store measurement
wrapper and matrix driver. Scoped writes avoid reading/writing unrelated page
and block rows; full writes still exhibit whole-workspace allocation and heap
block amplification, giving a direct comparison.

Run command:

```powershell
$env:ION_OF_NOTES_POSTGRES_PERF = '1'
$env:ION_OF_NOTES_POSTGRES_TEST_URL = 'postgres://...'
$env:ION_OF_NOTES_REQUIRE_POSTGRES_TESTS = '1'
$env:ION_OF_NOTES_POSTGRES_PERF_SCENARIOS = 'small,typical,large'
cargo test --locked --no-default-features --features postgres --test postgres_perf -- --nocapture --test-threads=1
```

## Measured results (2026-12-21, debug profile, Windows, PostgreSQL 16)

| Scenario | Operation | Duration | Alloc bytes | Heap blocks | Scans (seq/idx) | Rows ins/upd/del |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| small (10p/100b) | scoped_page_title | 21.81 ms | 90,980 | 20 | 1 / 11 | 1 / 3 / 0 |
| small | scoped_block_edit | 108.85 ms | 36,635 | 26 | 1 / 11 | 1 / 3 / 0 |
| small | full_workspace_replace | 44.10 ms | 603,269 | 31 | 3 / 10 | 1 / 3 / 0 |
| small | load_cluster_snapshot | 28.19 ms | 607,385 | 15 | 3 / 3 | 0 / 0 / 0 |
| typical (100p/5000b) | scoped_page_title | 20.07 ms | 322,844 | 27 | 1 / 11 | 1 / 3 / 0 |
| typical | scoped_block_edit | 28.43 ms | 36,979 | 27 | 1 / 11 | 1 / 3 / 0 |
| typical | full_workspace_replace | 349.43 ms | 28,799,676 | 526 | 3 / 10 | 1 / 3 / 0 |
| typical | load_cluster_snapshot | 245.21 ms | 28,837,957 | 510 | 3 / 3 | 0 / 0 / 0 |
| large (1000p/50000b) | scoped_page_title | 21.14 ms | 314,617 | 27 | 1 / 11 | 1 / 3 / 0 |
| large | scoped_block_edit | 20.26 ms | 37,003 | 27 | 1 / 11 | 1 / 3 / 0 |
| large | full_workspace_replace | 3,134.60 ms | 280,631,852 | 5,079 | 3 / 10 | 1 / 3 / 0 |
| large | load_cluster_snapshot | 2,939.24 ms | 284,986,533 | 5,063 | 5 / 3 | 0 / 0 / 0 |

Key observation: scoped page and block writes stay flat (about 20 ms,
~37-323 KB allocation, <=27 heap blocks) from 100 to 50,000 blocks, while full
writes and snapshot reads grow linearly to ~3 s, ~285 MB allocation and ~5,000
heap blocks at 50,000 blocks. `very_large` and `collab_heavy` remain available in
the harness but were not run in this debug-profile recording. WAL/database-size
deltas were also printed by the harness (scoped writes ~2-5 KB WAL and 8-32 KB
relation growth; reads emit no WAL).

## Remaining limitations

- Results are debug-profile timings on one Windows host; release baselines and
  CI artifacts should be produced by the scheduled performance workflow before
  making tighter numeric budgets.
- Full structural writes (create/delete/move/import/replace) still scan and
  serialize the whole workspace; a broader changed-set contract remains the
  next optimization if structural workloads dominate.
- Collaboration history writes still read `collab_versions` for validation;
  `collab_heavy` covers that path but was not executed in this recording.
- Snapshot reads still hydrate the full workspace by design for cluster
  fail-closed consistency.
