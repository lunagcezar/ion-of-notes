# Spec 524 - Coherent projection snapshot and revision capture

## Purpose and scope

Address R16-01 from the sixteenth deep code review. The projection cache paired
a full workspace/collaboration snapshot with a later `cluster_revisions()` read
from a different transaction; a collaboration commit in between could make the
older projection look current and let a subsequent unrelated write overwrite
the acknowledged mutation.

## Acceptance criteria

- `ClusterDocumentStore::load_cluster_projection()` returns the committed
  snapshot and its authoritative revision markers from one read unit; adapters
  that cannot provide both return `None`.
- PostgreSQL loads workspace, collaboration and revision markers in one
  repeatable-read transaction.
- SQLite loads metadata, pages, blocks, history and markers in one read
  transaction.
- Successful fenced writes report the exact committed revisions from the same
  write transaction (`persist_cluster_documents_fenced_scoped_revisions`); the
  server never validates an older snapshot with a later marker read.
- Legacy adapters without coherent projection support fall back to a full
  snapshot load without caching markers for reuse.
- Regression
  `tests/cluster.rs::concurrent_collaboration_commit_is_not_lost_to_stale_cached_projection`
  proves an unrelated write preserves a peer membership commit that landed
  while node A's snapshot was loading.
- PostgreSQL regression
  `tests/multi_node_postgres.rs::postgres_projection_pairs_snapshot_and_revisions_in_one_transaction`
  verifies the coherent pair and returned write revisions.

## Design

`src/store.rs` adds `ClusterProjectionSnapshot` and the two trait methods.
`src/store/postgres/snapshots.rs` extracts `read_cluster_revisions` for use in
snapshot and write transactions. `src/store/postgres/cluster_documents.rs`
returns revisions from the fenced write before commit. `src/server/cluster.rs`
installs only the revisions paired with the loaded snapshot or write.
`src/store/sqlite.rs` implements one-transaction projection loading.

## Verification

`cargo test --locked --test cluster concurrent_collaboration_commit_is_not_lost_to_stale_cached_projection`
and the PostgreSQL multi-node suite with `ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

Fallback adapters that only implement the legacy snapshot read do not cache
projection revisions and therefore reload on every clustered request.
