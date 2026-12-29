# Spec 502 - PostgreSQL follow-up verification, benchmark closure and documentation reconciliation

## Purpose and scope

Close the non-Android follow-up batch after the fourteenth deep code review
(R14-01–R14-12). Specs 499-501 implemented copy-on-write structural
persistence, schema v11 collaboration history hashing, the proactive identity
sweep, shared PostgreSQL interleaving fixtures, modularized PostgreSQL adapters,
the CRDT encoding/hydration benchmark and the blocked-write rolling replacement
rehearsal. This spec records the remaining measurement and verification
evidence and reconciles the guides, requirements, ledger and spec index.

## Acceptance criteria

- `docs/requirements.md`, `docs/data-model.md`, `docs/architecture.md`,
  `docs/operations/multi-node.md`, `docs/operations/deployment.md`, `docs/testing.md`,
  `docs/backlog.md`, `docs/index.md`, `docs/engineering/performance-roadmap.md`,
  `docs/technical-study-guide.md`, `AGENTS.md`, `README.md`,
  `docs/review-response.md`, `CHANGELOG.md` and `spec/README.md` describe schema
  v11, structural page-diff persistence, the PostgreSQL module directories,
  benchmark evidence and the schema 6→11 rolling rehearsal consistently.
- The R14 ledger links specs 499-502 for the completed follow-ups, including
  the proactive identity sweep, copy-on-write structural persistence,
  collaboration history hashing and blocked-write rehearsal, while keeping
  documented residual risks (full explicit replacements, CRDT generation
  encoding size, physical Android checks).
- `tests/docs.rs` verifies the guide records schema 6→11 and the
  `blocked-write-during-replacement` scenario.
- Final gates pass: `cargo fmt --check`, clippy for default/no-default and
  `postgres,redis`, core and full test passes, required PostgreSQL/Redis
  integration tests, opt-in PostgreSQL benchmarks, Docker rolling rehearsal,
  and documentation checks.

## Verification evidence

### Required PostgreSQL/Redis and core gates

- `tests/multi_node_postgres.rs` (20 tests), `tests/postgres_store.rs`
  (1 test) passed against disposable PostgreSQL 16 on port 25432 with
  `--test-threads=1`.
- `tests/deployment.rs::rolling_migration_rehearsal_script_covers_mixed_versions`
  passed after adding the scenario guard.
- `scripts/powershell/smoke-rolling-migration.ps1` passed on clean commit `959b471` on
  2026-12-22 (PostgreSQL 16.16, Redis 7.4.12, `working_tree_dirty=false`,
  schema 6→11): retained legacy publication recovery at sequence 4, late
  previous-schema publication recovery at sequence 5, blocked old-schema write
  rolled back while node A was replaced, mixed media/CRDT checks, and old v6
  image rejected schema 11 (`target/rolling-migration/summary.json`, ignored
  build output).

### PostgreSQL benchmark evidence

Debug-profile Windows/PostgreSQL 16 runs on 2026-12-21/22:

- `collab_heavy` before schema v11: scoped edits moved ~105 MB and ~160 ms
  because every retained snapshot was transferred and parsed; after schema v11:
  `scoped_page_title` 24.82 ms / 1,360,640 B, `scoped_block_edit`
  25.15 ms / 1,091,572 B, `structural_page_create` 29.85 ms / 1,389,526 B,
  `full_workspace_replace` 350.90 ms / 29,837,472 B, `load_cluster_snapshot`
  257.55 ms / 135,010,292 B (45-544 heap blocks; see spec 500 and
  `docs/engineering/performance-roadmap.md`).
- CRDT generation/hydration matrix (corrected by spec 504; the original
  fixture accidentally created `pages * blocks_per_page` blocks per page):
  10 pages x 10 blocks encoded 76,960 bytes (encode 0.25 ms / 168,380 B,
  decode 1.68 ms / 251,352 B, hydrate-all 2.45 ms / 237,824 B, one 1.37 ms);
  100 pages x 50 blocks encoded 3,917,185 bytes (encode 14.12 ms /
  13,216,690 B, decode 102.66 ms / 11,236,100 B, hydrate-all 13.60 ms /
  14,742,112 B, one 1.82 ms / 163,293 B) with zero WAL and index-only
  hydration. The original 778,070 / 403,320,781 figures are preserved in spec
  500 with the correction note.
- `very_large` release-profile run (5,000 pages / 250,000 blocks, run directly
  from the release test binary after `cargo test --locked --release
  --no-default-features --features postgres --test postgres_perf` timed out
  during the 21 min 22 s cold release compile, 2026-12-22, PostgreSQL 16,
  `--test-threads=1`):

| Operation | Duration | Alloc bytes | Heap blocks | Rows ins/upd/del |
| --- | ---: | ---: | ---: | ---: |
| scoped_page_title | 19.67 ms | 322,626 | 27 | 1/3/0 |
| scoped_block_edit | 21.68 ms | 37,084 | 27 | 1/3/0 |
| full_workspace_replace | 1,873.09 ms | 1,405,247,002 | 25,315 | 1/3/0 |
| load_cluster_snapshot | 2,198.81 ms | 1,458,526,141 | 25,299 | 0/0/0 |
| structural_page_create | 21.26 ms | 334,979 | 31 | 4/2/0 |

  The test passed in 687.02 s; the measured operations total ~4.1 s. **Correction
  (2026-12-22, spec 503):** the out-of-measurement time was a combination of a
  quadratic benchmark fixture (`Workspace::add_page` rebuilt the full derived
  index per page, so 5,000 pages rebuilt 250,000 block entries repeatedly) and
  row-by-row block seeding through `persist_snapshots`. Spec 503 builds the
  fixture directly, stages snapshot rows through PostgreSQL COPY, computes
  diffs server-side and batches changed rows; the release `very_large` rerun is
  recorded in spec 503/performance-roadmap section 14.

## Residual limitations

- Full explicit workspace replacement still serializes and parses changed page
  payloads; structural partial edits use the new page diff.
- Yrs generation encoding amplification remains a measured performance
  follow-up; the matrix is the baseline for any compaction/checkpoint design.
- Physical Android device/IME/accessibility checks remain out of scope for
  this batch.
