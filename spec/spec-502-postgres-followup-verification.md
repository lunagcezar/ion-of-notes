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
  `docs/multi-node.md`, `docs/deployment.md`, `docs/testing.md`,
  `docs/backlog.md`, `docs/index.md`, `docs/performance-roadmap.md`,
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
- `scripts/smoke-rolling-migration.ps1` passed on clean commit `959b471` on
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
  `docs/performance-roadmap.md`).
- CRDT generation/hydration matrix: 10 pages x 10 blocks encoded 778,070 bytes
  (encode 1.89 ms / 2.64 MB, decode 19.47 ms / 2.22 MB, hydrate-all 5.71 ms /
  2.82 MB, one 2.90 ms); 100 pages x 50 blocks encoded 403,320,781 bytes
  (encode 1.26 s / 847 MB, decode 9.29 s / 1.18 GB, hydrate-all 1.18 s /
  1.41 GB, one 11.97 ms / 12.38 MB) with zero WAL and index-only hydration.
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

  The test passed in 687.02 s; the measured operations total ~4.1 s, with the
  remaining time in the out-of-measurement fixture seed (`persist_snapshots`
  writing 250,000 block rows through one statement per row). That row-by-row
  seed/import amplification is recorded as a residual performance follow-up
  alongside the full-replacement read/serialize cost, so the optimized scoped
  and structural measurements are not overstated.

## Residual limitations

- Full explicit workspace replacement still serializes and parses changed page
  payloads; structural partial edits use the new page diff.
- Yrs generation encoding amplification remains a measured performance
  follow-up; the matrix is the baseline for any compaction/checkpoint design.
- Physical Android device/IME/accessibility checks remain out of scope for
  this batch.
