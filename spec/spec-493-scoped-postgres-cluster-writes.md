# Spec 493 - Scoped PostgreSQL cluster persistence for ordinary page and block edits

## Purpose and scope

Address R14-09 (and roadmap proposal 496): after spec 483 incremental row
updates avoided rewriting unchanged rows, but `write_all_pages` still read
every page and block row and serialized the complete workspace on every
mutation. This spec carries an explicit `ClusterWriteScope` hint from the
server mutation path to document adapters so ordinary page and block edits
read, serialize and update only the affected page's rows (or one page/block
row). Structural and full-workspace changes keep the safe full-snapshot path.

## Baseline behavior (before this spec)

- Every clustered page or block mutation called
  `persist_cluster_documents_fenced` with only the complete workspace; the
  PostgreSQL adapter queried all `workspace_pages` and all `workspace_blocks`,
  serialized every desired page/block JSON value, and diffed the full map.
- SQL row modifications were O(changed rows), but reads, serialization and
  memory remained O(P+B) even for changing one block's text.

## Acceptance criteria

- `ClusterWriteScope` supports `Full`, `MetadataOnly`, `Page(page_id)` and
  `Block { page_id, block_id }`; the trait default falls back to the existing
  full fenced write so non-PostgreSQL adapters remain correct.
- Explicit page mutations (`update_page`, page-properties PATCH, block-children
  PATCH) use `Page` scope; block PATCH/delete (`write_block`) uses `Block`
  scope; create/delete/move/import/full replace and unknown workspace-level
  mutations retain `Full` scope.
- PostgreSQL page scope reads only `workspace_pages WHERE id = $1` and
  `workspace_blocks WHERE page_id = $1`, serializes only that page's blocks,
  upserts only changed page/block rows and deletes only removed rows for that
  page. Block scope reads/writes at most the owning page row and one block row
  (or subtree), avoiding the target page's block scan and full-workspace scan.
- Fencing (`validate_cluster_write_start`/`commit`), workspace metadata,
  collaboration history, durable publication, mutation outcome and CRDT
  changes remain in the same transaction with identical semantics.
- Untouched pages/blocks retain their database timestamps (`updated_at`) and
  data after scoped page and block writes.

## Design and implementation

- `src/cluster/mod.rs`: added `ClusterWriteScope`.
- `src/store.rs`: added
  `ClusterDocumentStore::persist_cluster_documents_fenced_scoped` defaulting to
  the existing full fenced method.
- `src/store/postgres.rs`:
  - Overrode the scoped method; shared transaction logic in
    `persist_cluster_documents_in_transaction_scoped`.
  - `write_page_scoped`: scoped existence/JSON comparison for the page row,
    scoped block query/map, changed-row upsert via `upsert_block_row`, and
    deletion of blocks no longer present for that page.
  - `write_block_scoped`: compares the owning page row if needed, looks up the
    target slot in the in-memory page tree, upserts only a changed block row or
    deletes the subtree when absent.
  - `MetadataOnly` writes only workspace metadata plus collaboration,
    publication/outcome and CRDT changes.
  - Full scope still calls `write_all_pages` and cleans removed CRDT documents.
- `src/server/persistence.rs` and `src/server.rs`: plumb `ClusterWriteScope`
  from the mutation path to `persist_cluster_documents_fenced_scoped`.
- Call sites updated to `write_page`: `usecases/pages.rs::update_page`,
  `handlers/blocks.rs` block-children PATCH, `handlers/databases.rs`
  page-properties PATCH. `write_block` passes `Block`; all others keep `Full`.

### Alternatives considered

- *Implicitly infer scope from `ChangeOp` + page id*: rejected because comment
  creation and other operations use real page IDs with `ChangeOp::Create` or
  `Update` without changing page rows; explicit scope avoids misclassification.
- *Track a dirty set in `Workspace`*: larger domain change; explicit server
  scope covers the hot page/block paths now, while full scope remains safe.
- *Full change-set contract (`WorkspaceChanges`)*: the next step if create /
  delete / structural paths need proportional cost; documented as follow-up.

## Tests (red before implementation, green after)

`tests/multi_node_postgres.rs::postgres_scoped_cluster_writes_update_only_target_rows`:

1. Seeds a multi-page workspace and records all page/block `updated_at`
   timestamps.
2. Performs a fenced write with `ClusterWriteScope::Page("p-home")` changing
   only the page title; asserts only `p-home`'s page timestamp changed, all
   block timestamps (including `p-home` blocks) are unchanged, and another
   page's timestamp is unchanged.
3. Performs a fenced write with `ClusterWriteScope::Block { page_id, block_id }`
   changing one block's text; asserts the owning page row timestamp is
   unchanged from step 2, only that block's timestamp changed, all other blocks
   retain timestamps, and reloaded state contains the new text.
4. Existing `postgres_multi_node_servers_share_rest_crdt_media_and_restart_state`
   exercises the scoped server PATCH path end to end; existing full-snapshot
   incremental test remains green for structural writes.

## Verification

- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_scoped_cluster_writes_update_only_target_rows -- --test-threads=1`
  passed.
- `postgres_multi_node_servers_share_rest_crdt_media_and_restart_state` passed
  against disposable PostgreSQL 16.

## Remaining limitations

- Full workspace create/delete/move/import/replace paths still scan and
  serialize the whole workspace; a broader `WorkspaceChanges` contract and
  benchmark matrix remain follow-up (spec 495).
- Block scope looks up the target block in the owning page's in-memory tree
  (O(blocks in page)) but performs O(1) database row reads/writes.
- Collaboration history persistence still reads all `collab_versions` rows to
  validate history; that amplification is separate from page/block writes.
