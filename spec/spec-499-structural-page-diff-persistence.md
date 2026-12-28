# Spec 499 - Structural page-diff persistence for PostgreSQL cluster writes

## Purpose and scope

Complete the R14-09 residual: spec 493 made ordinary page/block edits scoped,
but structural operations (page create/delete/move/import and whole-workspace
replacements in the cluster path) still requested `ClusterWriteScope::Full`,
reading and serializing every page and block in PostgreSQL. This spec adds
copy-on-write page-diff detection in the domain/application boundary and a
`Pages { changed, removed }` scope so structural edits update only affected
pages, delete removed pages/blocks/CRDT rows, and stay proportional to the
number of changed pages.

## Reproduced baseline (before this spec)

- `Workspace` uses `Arc`-backed `Page`/`Block` payloads for snapshot sharing,
  but the server did not compare the last durable snapshot to the mutated
  workspace. Every clustered structural write passed `Full`.
- On a 10-page/100-block workspace, adding one child page rewrote/scanned the
  full workspace through `Full` (636 KB allocation, 3 seq scans, 31 heap
  blocks in the benchmark fixture). At 1,000 pages/50,000 blocks the full path
  reaches ~281 MB allocation and ~5,079 heap blocks.

## Acceptance criteria

- `Workspace::changes_since(&after)` returns deterministic `WorkspaceChanges`
  lists: changed pages include added pages, pointer-changed pages, moved pages
  and pages whose index changed (reorder/removal shifting positions); removed
  pages preserve baseline order. Unchanged pages sharing their `Arc` payload
  are not reported.
- Copy-on-write helpers (`remove_subpage_markers`, `trash_page`, `restore_page`,
  `normalize_subpage_lists`) do not clone/mutate unchanged `Page` handles while
  scanning; otherwise pointer diff would over-report all pages.
- The clustered server stores its last durable workspace snapshot, refreshes it
  on state sync, successful fenced persistence and failure reload, and resolves
  a requested `Full` scope using `changes_since`:
  - no changed/removed pages -> `MetadataOnly`;
  - otherwise -> `Pages { changed, removed }`;
  - missing baseline or explicit `Page`/`Block` hint -> unchanged fallback.
- PostgreSQL handles `Pages` by calling the page-scoped writer for each changed
  page, deleting rows for removed pages (`workspace_blocks`, `workspace_pages`,
  `cluster_crdt_documents`), and retaining transaction fencing, meta/collab,
  publication/outcome and CRDT changes.
- Existing full replace (`Full`) remains available for callers/tests and still
  diffs rows; structural server requests (create/delete/move) update only
  affected rows and leave unchanged page/block timestamps untouched.
- Benchmark matrix includes `structural_page_create`; it should remain flat as
  workspace size grows.

## Design and implementation

- `crates/ion-model/src/page.rs`: added `Page::ptr_eq` for snapshot-handle identity.
- `crates/ion-model/src/diff.rs`: added public `WorkspaceChanges { changed_pages,
  removed_pages }` and `Workspace::changes_since`. Uses a map of baseline page
  ids to `(index, &Page)`, compares index equality plus `ptr_eq`, and computes
  removed ids by membership. Re-exported via `model.rs`/`lib.rs`.
- `crates/ion-model/src/workspace.rs`: `remove_subpage_markers`, `trash_page`,
  `restore_page` and `normalize_subpage_lists` first identify immutable
  affected indices/conditions, then mutate only those pages so baseline-shared
  `Arc`s remain pointer-identical for unaffected pages.
- `src/cluster/mod.rs`: added `ClusterWriteScope::Pages { changed, removed }`.
- `src/store/postgres.rs`: transaction handler deletes removed pages/blocks/CRDT
  rows and calls `write_page_scoped` for each changed page; existing `Full`
  cleanup remains unchanged.
- `src/server.rs` / `src/server/persistence.rs`:
  - `Runtime.persisted_workspace` holds the last accepted durable workspace.
  - `remember_persisted_workspace()` refreshes it on cluster state sync and
    failure reload.
  - `persist_cluster_document_scoped` resolves `Full` via `changes_since`
    against that baseline and stores the accepted snapshot after success.
- `tests/postgres_perf.rs`: added a structural create operation using the same
  copy-on-write diff that the server uses.

### Alternatives considered

- *Deep equality over all pages*: would avoid needing COW pointer semantics but
  costs O(P) content comparison and risks expensive block comparisons;
  rejected.
- *Server call-site dirty sets*: many usecases mutate tree/page subsections
  (parents, subtrees, moves), so a single diff source in `Workspace` is less
  error-prone and covers imports/replacements.
- *Always MetadataOnly for server mutations*: wrong for structural changes;
  `changes_since` is the authority.

## Tests (red before implementation, green after)

- `tests/model.rs::workspace_changes_since_uses_copy_on_write_page_handles`:
  verifies no change detection, single page title change, added child + parent
  marker (ordered changed list), removed page, and page reorder/position shift.
- `tests/multi_node_postgres.rs::postgres_structural_page_diff_scope_updates_changed_and_removes_deleted_rows`:
  seeds workspace, performs a diff-scoped write that changes `p-home`, adds a
  page under it and removes another page (plus a fake CRDT document for the
  removed page). Asserts reloaded state, removed page/block/CRDT row deletion,
  unchanged page timestamp preservation and unchanged block timestamps.
- `tests/multi_node_postgres.rs::postgres_server_structural_mutations_use_page_diff_scope`:
  drives actual HTTP `POST /api/pages` (child) and `DELETE /api/pages/{id}`
  through a clustered `WorkspaceServer`; asserts new page row exists/blocks are
  deleted, while unrelated `p-start` page/block timestamps remain untouched.
- Extended `tests/postgres_perf.rs` small run: `structural_page_create` measured
  ~22.4 ms, ~104 KB allocation, 1 seq scan, 27 heap blocks versus
  `full_workspace_replace` ~26.4 ms, ~636 KB allocation, 3 seq scans, 31 heap
  blocks on 10 pages/100 blocks.

## Verification

- `cargo test --locked --no-default-features --test model workspace_changes_since_uses_copy_on_write_page_handles`
  passed.
- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_server_structural_mutations_use_page_diff_scope`
  passed against disposable PostgreSQL 16.
- `postgres_structural_page_diff_scope_updates_changed_and_removes_deleted_rows`
  passed.
- `ION_OF_NOTES_POSTGRES_PERF=1 ... ION_OF_NOTES_POSTGRES_PERF_SCENARIOS=small cargo test --locked --no-default-features --features postgres --test postgres_perf -- --nocapture --test-threads=1`
  passed.

Commit: `a228859`.

## Remaining limitations

- Workspace metadata (`workspace_meta` JSON) and collaboration history are still
  written as whole JSON documents; main page/block amplification is addressed.
- Full replacement with entirely new page payloads (e.g. JSON parsed workspace
  PUT) reports all pages changed by pointer identity and therefore uses the
  full page set; this is intentional because content identity cannot be proven
  without deep comparison, and the path is inherently large.
- `very_large`/`collab_heavy` benchmark execution and module-size modularization
  remain separate follow-up specs.
