# Spec 476 - Consistent PostgreSQL workspace and collaboration snapshots

## Purpose and scope
Workspace, page/block and collaboration history reads use one repeatable-read transaction snapshot; clustered state sync loads both documents together.

## Acceptance criteria
- `PostgresStore::load_cluster_snapshot` reads workspace and collaboration through one snapshot and `sync_cluster_state` prefers it.
- Concurrent metadata/page/history modifications never produce a torn snapshot.
- `postgres_snapshots_use_one_committed_transaction_snapshot` verifies blocked readers observe one committed generation.

## Test scenarios
- Repeatable-read transactions and `ClusterSnapshot` port implemented.

## Design and implementation


## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
