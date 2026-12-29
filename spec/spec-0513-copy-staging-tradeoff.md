# Spec 513 - Investigate PostgreSQL COPY staging allocation and duration trade-off

## Purpose and scope

Address R15-07 from the fifteenth deep code review. Spec 503 reduced full
snapshot allocation sharply (`1,405,247,002 B -> 189,445,569 B` release
`very_large`) while the isolated `full_workspace_replace` duration increased
(`1,873 ms -> 5,664 ms`). This investigation measures the staging phases
separately and keeps the allocation improvement.

## Investigation evidence

Temporary instrumentation of `write_all_pages`/`stage_desired_rows` was run in
the debug `large` scenario (1,000 pages / 50,000 blocks, PostgreSQL 16,
2026-12-27) and then removed. Two `write_all_pages` calls occur in that
scenario: the initial fixture seed and the isolated full replacement.

| Phase | Fixture seed | Full replacement |
| --- | ---: | ---: |
| Temporary table DDL | 4.1 ms | 4.5 ms |
| Pages COPY | 30.5 ms | 43.2 ms |
| Blocks serialize + COPY | 3,488.0 ms | 3,323.8 ms |
| Upsert pages | 18.6 ms | 4.4 ms |
| Upsert blocks | 958.0 ms | 122.5 ms |
| Delete pages | 2.0 ms | 2.0 ms |
| Delete blocks | 27.3 ms | 27.3 ms |
| Total measured in `write_all_pages` | 4,528.5 ms | 3,523.0 ms |

The isolated full replacement reported 3,558.4 ms / 43.5 MB allocation
(consistent with the staging total plus transaction wrapper/commit). Block
JSON serialization + COPY into the temporary table accounts for ~94% of the
replacement duration; server-side row comparison and upsert/delete are small.
Temporary table primary-key index vs. create-index-after-COPY was also tried:
changing it did not materially alter staging cost, so the existing schema was
kept.

## Decision

- Keep COPY staging and server-side diff; do not revert the 7.4x allocation
  reduction for a benchmark-only duration difference.
- Further reduction requires avoiding repeated JSON serialization/transfer of
  unchanged blocks (for example cached per-block serialization or binary COPY
  plus content identities) and must be benchmarked against both allocation and
  complete request latency from spec 510/511.
- `docs/engineering/performance-roadmap.md` records the breakdown; no production source
  change remains from the temporary instrumentation.

## Tests / verification

- Instrumentation was temporary and removed; `git status` clean after this
  spec except documentation/spec additions.
- Existing `postgres_write_read_amplification_matrix` and clustered benchmark
  remain the reproducible measurements.

## Residual limitations

- Per-phase timers are debug-profile observations, not a release profiler;
  release operations are recorded separately.
- Physical Android verification remains out of scope.
