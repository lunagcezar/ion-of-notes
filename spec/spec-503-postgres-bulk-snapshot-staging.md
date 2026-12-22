# Spec 503 - PostgreSQL bulk snapshot staging and byte-compatible block projections

## Purpose and scope

Remove the remaining PostgreSQL write-amplification follow-ups recorded by
spec 502:

1. Initial snapshots (first persist, imports, tests, restores) wrote pages and
   blocks through one `execute` round-trip per row.
2. Full snapshot replacement read every existing page/block JSON row into Rust
   and serialized every desired row into client-side maps before comparing.
3. `stored_block_json` cloned each `Block` and cleared `children`, triggering a
   full `BlockData` clone (including strings/vectors) for every serialized
   block.
4. The benchmark fixture built large workspaces through repeated
   `Workspace::add_page` calls, which rebuild the full derived index each time
   (`O(pages^2 * blocks_per_page)`), dominating combined setup timings.

The change keeps the store contract, row schema and JSON bytes unchanged for
rolling compatibility.

## Acceptance criteria

- Given a full snapshot write, desired pages/blocks are staged into
  transaction-local `ON COMMIT DROP` tables through PostgreSQL `COPY` text
  format, with correct escaping of `\`, tabs, newlines, carriage returns and
  NULL parents.
- PostgreSQL computes the changed set: existing byte-identical rows are not
  rewritten (including `updated_at`), changed/new rows are upserted, removed
  pages/blocks are deleted, and no existing JSON payload is transferred to the
  Rust client.
- Given a page-scoped or recursive block write with many rows, changed blocks
  are upserted in bounded multi-row statements (`1,000` rows per statement),
  preserving existing single-block semantics.
- Stored block JSON remains byte-compatible with `Block` model serialization
  (field order, default fields and `skip_serializing_if` behavior), verified
  by comparing the stored row with `serde_json::to_string` of the model block
  with cleared children.
- Both opt-in PostgreSQL benchmark tests ensure schema migrations before
  truncating, so they work against a fresh disposable database.
- The benchmark workspace fixture populates pages directly and rebuilds the
  block index once, preserving the same logical workspace without the
  quadratic construction cost.
- Regression coverage:
  - `tests/multi_node_postgres.rs::postgres_bulk_snapshot_copy_roundtrips_special_content_and_removals`
    (COPY escaping, bulk seed, removal, changed/unchanged timestamps, 1,205-block
    batched page rewrite, byte-compatible JSON).
  - Existing 20 PostgreSQL multi-node tests and `tests/postgres_store.rs`.
  - Opt-in benchmark matrix (debug/release evidence below).

## Implementation

- `src/store/postgres/workspace.rs`:
  - `stage_desired_rows` creates `desired_pages`/`desired_blocks` temp tables
    and streams desired rows into `COPY ... FROM STDIN` buffers of 1 MiB.
  - `write_all_pages` performs SQL `INSERT ... SELECT` with `WHERE NOT EXISTS`
    comparisons and `ON CONFLICT` updates, then anti-join deletes; unchanged
    rows are skipped server-side and keep their timestamps.
  - `upsert_block_rows` batches page-scoped/recursive writes into multi-row
    statements; `write_page_scoped`, `write_block_row` and
    `write_blocks_recursive` use it.
  - `StoredBlockJson` borrows block fields and serializes `children: []`
    without cloning the shared `BlockData`; attributes match `BlockData`
    exactly (`image` skipped when absent, default `colors` skipped).
- `tests/postgres_perf.rs`:
  - `workspace_fixture` assigns pages directly and calls `blocks_changed()`.
  - Benchmark tests open the schema before truncating.
  - `run_scenario` prints setup timing (`fixture_seed_ms`, split below once
    finalized) to separate fixture construction from database persistence.
- `tests/multi_node_postgres.rs`: new bulk snapshot regression described above.

## Verification evidence

Debug-profile Windows/PostgreSQL 16 run on 2026-12-22 (final code):

| Scenario | Operation | Duration | Alloc bytes |
| --- | --- | ---: | ---: |
| large (1,000p/50,000b) | combined fixture seed | 4,662 ms | — |
| large | scoped_page_title | 37.83 ms | 269,170 |
| large | scoped_block_edit | 34.67 ms | 36,373 |
| large | full_workspace_replace | 3,557 ms | 43,519,253 |
| large | load_cluster_snapshot | 3,033 ms | 284,986,541 |
| large | structural_page_create | 41.99 ms | 307,313 |

Compared with the spec 495 debug baseline at 50,000 blocks:
`full_workspace_replace` allocation fell from 280,631,852 B to 43,519,253 B
(6.4x) and combined fixture seed from 79,721 ms (including the quadratic
fixture bug) to 4,662 ms. The debug large run completed in 21.84 s (22.4 s
before the borrowed JSON projection optimization).

Release-profile `very_large` run (5,000 pages / 250,000 blocks, PostgreSQL 16,
2026-12-22, `--test-threads=1`, after the fixture/COPY/borrowed-JSON changes):

| Operation | Duration | Alloc bytes | Heap blocks |
| --- | ---: | ---: | ---: |
| combined fixture seed | 10,852.69 ms | — | — |
| scoped_page_title | 33.99 ms | 277,405 | 28 |
| scoped_block_edit | 18.92 ms | 36,373 | 27 |
| full_workspace_replace | 5,663.89 ms | 189,445,569 | 50,611 |
| load_cluster_snapshot | 2,680.14 ms | 1,470,377,669 | 25,299 |
| structural_page_create | 33.95 ms | 291,137 | 31 |

The test passed in 28.75 s (a repeat direct-binary run took 27.06 s). Compared
with the spec 502 release run of 687.02 s, the setup time fell by ~24x after
fixing quadratic fixture construction and switching to COPY staging. Full
replacement allocation fell from 1,405,247,002 B to 189,445,569 B (7.4x) by
removing existing-JSON transfer/parsing and borrowed block serialization;
release wall time for the explicit `ClusterWriteScope::Full` path increased
from 1,873 ms to 5,664 ms in this run because desired rows are still serialized
and staged into temp tables, while normal server replacements resolve to page
diffs and scoped/structural rows stay unchanged.

Regression coverage: `tests/multi_node_postgres.rs` 21 tests (including
`postgres_bulk_snapshot_copy_roundtrips_special_content_and_removals`),
`tests/postgres_store.rs` (1), core 589, default 830, PostgreSQL/Redis
integration 21+1+1, docs 6, `fmt`, and clippy default/no-default/`postgres,redis`
all passed.

## Remaining limitations

- Full explicit `ClusterWriteScope::Full` writes still serialize the desired
  workspace into staging rows; the server normally resolves whole-workspace
  replacements to a page diff against the persisted baseline, and scoped/
  structural mutations avoid full serialization.
- Server full-scope writes still parse desired JSON; only the existing-row
  transfer and parse were removed.
- Physical Android device/IME/accessibility checks remain out of scope.
