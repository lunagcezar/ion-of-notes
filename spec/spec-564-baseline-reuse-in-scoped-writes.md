# Spec 564 - Baseline-aware scoped writes and single serialization of changed blocks

## Purpose and scope

Close the remaining block-serialization fallback where PostgreSQL scoped page
and block writes serialized every block in the affected page (and SQLite
rewrote every block row for a page or full snapshot) even when unchanged
blocks already had stored JSON. Now unchanged blocks reuse stored JSON across
full and scoped writes; genuinely changed or new blocks serialize once for the
write that changes them.

## Acceptance criteria

- `WorkspaceServer` supplies its persisted workspace baseline to every fenced
  scoped write containing a workspace, not only `ClusterWriteScope::Full`.
- PostgreSQL `write_page_scoped` and `write_block_scoped` compare desired blocks
  with the baseline by `Block::same_stored_payload`; unchanged blocks reuse
  existing row JSON without serialization, moved blocks update only
  page/parent/position columns, and genuinely new/changed blocks serialize once.
- PostgreSQL `Pages` scope forwards the same baseline to each changed page.
- SQLite `persist_page` diffs blocks against existing rows by deserialized
  stored block content, skipping serialization for unchanged blocks, updating
  only location columns for moved blocks and serializing changed/new blocks.
- SQLite `persist_block` compares the existing block row before serializing and
  updates only location when content matches.
- SQLite full `write_all_pages` diffs persisted pages/blocks, skips serialization
  for unchanged blocks, serializes only new/changed blocks once, updates moved
  rows and removes disappeared pages/blocks.
- Regressions verify non-canonical stored JSON is preserved for unchanged
  blocks in PostgreSQL page-scoped and SQLite page/full writes, while changed
  blocks update and reloaded workspaces match the candidate.

## Test scenarios

- Red: `tests/sqlite_store.rs::sqlite_page_persist_reuses_unchanged_block_json`
  failed before the change because the unchanged block row was rewritten as
  canonical JSON (losing intentional trailing whitespace).
- Red: `tests/multi_node_postgres/persistence.rs::postgres_page_scoped_baseline_reuses_unchanged_block_json`
  was added and passes with baseline-aware scoped writes.
- Green: all SQLite tests and both PostgreSQL baseline regression tests pass.

## Implementation

- `src/server/persistence.rs`: pass persisted baseline for all workspace scopes.
- `src/store/postgres/cluster_documents.rs`: pass baseline to scoped page/block
  writers.
- `src/store/postgres/workspace.rs`: baseline-aware scoped block traversal,
  location-only updates, lazy serialization; existing full-scope content-aware
  COPY reuse remains.
- `src/store/sqlite.rs`: existing-row block diff for page/block/full writes.
- `tests/multi_node_postgres/persistence.rs`, `tests/sqlite_store.rs`: baseline
  reuse/serialization regressions.

## Verification

Focused PostgreSQL and SQLite regressions plus full external PostgreSQL suite,
core/desktop/default gates, fmt and clippy matrices recorded in the commit and
final report.

## Residual limitations

Genuinely new or changed blocks still require one JSON serialization for the
storage row that first records them; unchanged blocks no longer pay that cost
on scoped or full writes.
