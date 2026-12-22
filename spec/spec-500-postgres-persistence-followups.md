# Spec 500 - PostgreSQL persistence follow-ups: history hashing, identity sweep, interleaving fixtures and adapter modules

## Purpose and scope

Close the remaining PostgreSQL persistence follow-ups from R14-09/R14-10 and
roadmap proposals 493/497/498:

1. collaboration-heavy benchmark revealed every write transferred and parsed
   all retained `collab_versions` snapshots (~105 MB allocation and ~160 ms per
   scalar edit in the `collab_heavy` scenario);
2. identity retention was lazy only and did not proactively sweep dormant
   workspaces;
3. concurrency tests duplicated DB lock/wait code instead of sharing
   deterministic interleaving fixtures;
4. `src/store/postgres.rs` and `src/cluster/postgres.rs` had grown into
   1,900/900-line modules mixing unrelated responsibilities.

## Acceptance criteria

- `collab_versions` stores a `snapshot_sha256` column (schema v11, nullable for
  rolling compatibility) and new writes insert it; existing rows are backfilled
  by migration. Writes compare metadata + cached/generated SHA-256 instead of
  reading/parsing every stored snapshot. Old-schema nodes leaving NULL hashes
  are still validated via SQL fallback.
- `PageSnapshot` caches its SHA-256 digest and supports construction with a
  stored digest, so repeated validation neither re-transfers nor re-hashes
  unchanged snapshots; conflicting snapshot content with identical metadata is
  still rejected (shared history contract).
- `PostgresSharedAdapters::prune_expired_publications(workspace_id)` and
  `prune_expired_publications_all()` proactively delete expired identities
  while protecting pending publications; startup performs a best-effort sweep.
- Shared `tests/common/postgres_interleaving.rs` provides `DatabaseRowLock`
  (BEGIN + lock statement on an independent connection, rollback on drop) and
  `wait_for_blocked_sessions` using `pg_stat_activity`; selected lease tests use
  it.
- PostgreSQL store and cluster adapters are split into responsibility-focused
  modules under `src/store/postgres/` and `src/cluster/postgres/` preserving
  all public paths and behavior; AGENTS and architecture docs list the new
  files.
- `tests/postgres_perf.rs` gains a CRDT encoding/decoding and PostgreSQL
  document hydration benchmark (`postgres_crdt_encoding_and_hydration_matrix`).

## Design and implementation

### Collaboration history hashing (schema v11)

- `src/store/postgres/migrations.rs`: migration `current < 11` adds
  `collab_versions.snapshot_sha256 TEXT`, backfills existing rows with
  `encode(sha256(convert_to(snapshot,'UTF8')),'hex')`, records version 11.
  `src/store/postgres/collaboration.rs::write_collab` selects metadata plus
  `COALESCE(snapshot_sha256, encode(sha256(...),'hex'))`, compares incoming
  metadata and `PageSnapshot::sha256_hex()` only, updates/deletes changed rows,
  and inserts new rows with the digest. `read_collab` selects the digest and
  constructs `PageSnapshot::from_encoded_with_sha256`.
- `src/collab/page_snapshot.rs`: `PageSnapshot` stores cached `OnceLock<String>`
  SHA-256, exposes `sha256_hex()` and `from_encoded_with_sha256`; serialization
  and equality semantics are unchanged.
- `tests/common/history_contract.rs`: adds a same-key/same-metadata but
  different-snapshot conflict assertion exercised by JSON/SQLite/PostgreSQL.

### Proactive identity retention sweep

- `src/cluster/postgres/mod.rs`: `prune_expired_publications` takes the
  workspace advisory lock, computes the database-time cutoff and deletes
  expired identities not referenced by `cluster_publications`;
  `prune_expired_publications_all` iterates distinct workspaces.
- `src/app.rs`: PostgreSQL startup calls the global sweep and logs a warning on
  maintenance failure without preventing startup.

### Shared interleaving fixtures

- `tests/common/postgres_interleaving.rs`: feature-gated `DatabaseRowLock` and
  `wait_for_blocked_sessions`, replacing ad-hoc transaction/monitor boilerplate
  in lease deadline/expiry tests.
- `tests/multi_node_postgres.rs`: refactored row-lock tests use the fixture;
  retention test also asserts the proactive sweep.

### Modularization

- `src/store/postgres/`: `mod.rs` (facade/pool/open), `migrations.rs`,
  `workspace.rs` (metadata/pages/blocks/readers), `collaboration.rs`
  (metadata/history), `snapshots.rs`, `initialization.rs`, `fencing.rs`,
  `cluster_documents.rs`, `authentication.rs`.
- `src/cluster/postgres/`: `mod.rs` (adapter facade/builders), `database_time.rs`,
  `leases.rs`, `workers.rs`, `events.rs`, `content.rs`.
- Public API (`PostgresStore`, `PostgresSharedAdapters`, `db_now_ms`) and module
  paths are unchanged; `AGENTS.md` and `docs/architecture.md` module maps updated.

### Benchmark results

`collab_heavy` (100 pages/5,000 blocks + 800 history revisions) before/after the
hash change in debug profile on Windows/PostgreSQL 16 (2026-12-21):

| Operation | Before (alloc / time) | After (alloc / time) |
| --- | ---: | ---: |
| `scoped_page_title` | 105,338,168 B / 160.62 ms | 1,360,640 B / 24.82 ms |
| `scoped_block_edit` | 105,051,087 B / 161.64 ms | 1,091,572 B / 25.15 ms |
| `structural_page_create` | 105,341,886 B / 161.16 ms | 1,389,526 B / 29.85 ms |
| `full_workspace_replace` | 133,822,720 B / 468.51 ms | 29,837,472 B / 350.90 ms |
| `load_cluster_snapshot` | 133,325,981 B / 405.47 ms | 135,010,292 B / 257.55 ms |

The CRDT encoding/hydration matrix on 10 pages x 10 blocks measured 778,070
document bytes, encode 1.89 ms / 2.64 MB alloc, decode 19.47 ms / 2.22 MB,
hydrate-all 5.71 ms / 2.82 MB, single hydrate 2.90 ms; on 100 pages x 50
blocks it measured 403,320,781 document bytes, encode 1.26 s / 847 MB, decode
9.29 s / 1.18 GB, hydrate-all 1.18 s / 1.41 GB, single hydrate 11.97 ms /
12.38 MB. This records the generation-size amplification as a measured
residual follow-up rather than silently claiming optimization.

**Correction (2026-12-22, spec 504):** the initial CRDT matrix fixture passed
`pages * blocks_per_page` to `workspace_fixture`, which already interprets its
second argument as blocks per page. The `crdt_100_pages` run therefore
measured 100 pages x 5,000 blocks (500,000 blocks), not 100 x 50, inflating
every reported value about 100x. The corrected matrix (100 pages x 50 blocks)
measures 3,917,185 encoded bytes, encode 14.12 ms / 13.2 MB, decode 102.66 ms /
11.2 MB, hydrate-all 13.60 ms / 14.7 MB, single hydrate 1.82 ms; the
10 pages x 10 blocks case is 76,960 bytes. Spec 504 also makes authoritative
generation replacement delta-only so repeated replacements no longer re-encode
unchanged structure/text; the residual is now the single-generation state copy
cost, not multi-hundred-MB benchmark amplification. See spec 504 for exact
before/after tables.

## Tests

- `tests/postgres_perf.rs::postgres_crdt_encoding_and_hydration_matrix` (opt-in)
  and `postgres_write_read_amplification_matrix` `collab_heavy` scenario.
- `tests/common/history_contract.rs` snapshot content conflict (via
  `tests/postgres_store.rs` and SQLite tests).
- `tests/multi_node_postgres.rs` schema migration assertions updated to v11;
  proactive sweep assertion in retention test; row-lock tests use shared
  fixtures.
- Existing 20 PostgreSQL adapter tests, postgres store contract, and full
  default/no-default suites.

## Verification

- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres --test postgres_store -- --test-threads=1` passed (20 + 1) against disposable PostgreSQL 16.
- `cargo test --locked --no-default-features --features postgres --test postgres_perf` (opt-in scenarios) verified.
- Formatting and lint/test matrices rerun before final commit.

Commit: `4ed49a8`.

## Remaining limitations

- `collab_versions` still stores full encoded page snapshots; hash caching
  removes read/parse amplification but not storage size.
- Corrected CRDT matrix measurement (spec 504) shows 3.9 MB total state for
  5,000 blocks and ~0.9 s / 78 MB debug allocation to copy a 5,000-block
  generation document once; repeated replacements now only append changed
  content (do not run large collaborative matrices in the default gate).
- Full freedesktop physical/mobile verification is outside this spec.
