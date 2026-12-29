# Spec 461 — Authoritative collaborative document generations

## Purpose and scope

Resolve the twelfth-review reproduced content duplication (R12-01, R12-02)
and establish the architectural generation contract requested by R12-04
([ADR-025](../docs/adr/adr-025-authoritative-collaborative-generations.md)).
Cluster nodes no longer independently reconstruct the CRDT history from local
partial state. The shared cluster document store persists one authoritative
Yrs document state per page and commits it in the same transaction as the
workspace, collaboration and publication record. This spec covers the
in-memory and SQLite/PostgreSQL adapter contracts; independent production
multi-node deployment verification remains pending.

## Evidence

- `tests/cluster.rs` missing-origin REST replacement followed by lazy CRDT
  initialization and a collaborative edit produced `Rest body plus wsRest
  body plus ws` on the peer and persisted duplicated content after a further
  peer edit.
- `src/server/cluster.rs` carried replacement updates only from the origin's
  existing documents; `src/server/crdt.rs` lazily seeded a different history
  when the origin had no document.
- ADR-024 already defines the atomic database transaction as the acceptance
  point for clustered document mutations. R12-04 recommends persisting
  authoritative Yrs document state rather than adding another independent
  reconstruction heuristic.

## Acceptance criteria

- Given a page document exists on one node and an origin without a document
  performs a REST replacement, when the origin initializes its document and
  applies a collaborative update, then immediate and delayed peer replay
  produce the exact single-copy content on both nodes and in persisted shared
  storage.
- Given a returning client holds the old document state vector, when it syncs
  from the receiving node, then it converges to the exact replacement content
  without duplicated text.
- Given the receiving node accepts a further collaborative edit, when the
  shared workspace is reloaded from storage, then the stored text contains the
  peer edit once.
- Given a third node initializes after the edits, when it synchronizes and
  repeats synchronization, then its generation matches the existing nodes,
  its content is exact and repeated sync is idempotent.
- Given a clustered CRDT document is created, replaced, updated or removed,
  then its authoritative state is persisted with the same atomic cluster
  document transaction as the workspace and publication record.
- Given an event-log reset occurs, when nodes recover, then they reload the
  authoritative collaborative generation instead of independently rebuilding
  divergent histories.

## Test scenarios (written before implementation)

1. `tests/cluster.rs` `missing_origin_rest_then_crdt_replay_converges_when_immediate`
   and `..._when_delayed`: only the peer seeds the document; origin REST
   replacement, lazy origin sync, collaborative edit, immediate and delayed
   peer replay, exact node projections, returning baseline client, peer edit
   persisted to `WorkspaceStore`, third-node initialization and repeated sync.
   (Red observed: `Rest body plus wsRest body plus ws`.)
2. `tests/cluster.rs` `event_log_reset_loads_the_shared_authoritative_generation`:
   after reset both nodes load one authoritative generation and stored content.
3. Existing `paused_node_replays_rest_change_then_crdt_update_without_duplication`,
   `origin_without_crdt_document_preserves_peer_history_on_rest_and_workspace_replace`
   and two-node reset convergence remain green.
4. `tests/migrations.rs` schema migration reaches version 4 and creates the
   `cluster_crdt_documents` table without data loss.

## Design

- `ClusterDocumentStore::persist_cluster_documents` accepts `ClusterCrdtChanges`
  (`documents` and `removed`) and applies them in the same SQLite/PostgreSQL
  transaction as workspace, collaboration, publication and mutation outcome.
- SQLite migration version 4 and PostgreSQL migration version 5 add
  `cluster_crdt_documents` keyed by `(workspace_id, page_id)` with a binary
  full document state.
- `ClusterDocumentStore` also exposes document load, single-document persist
  for lazy seeding and list-all load for replacement/reset recovery.
- `CrdtStore` can encode/decode complete Yrs document state and install an
  authoritative document.
- Cluster CRDT sync/update paths require the authoritative stored document;
  missing documents seed lazily and persist under the caller's workspace
  lease. REST replacement planning hydrates authoritative documents first.
- Remote cluster events reload the authoritative stored documents after
  replaying carried replacement updates, and reset recovery reloads them
  rather than reseeding divergent local histories.
- ADR-025 records the generation ownership decision and the stale-client
  reconciliation policy (carried history-preserving replacement updates).

## Plan / tasks

- [x] Add failing immediate/delayed missing-origin regressions and observe red.
- [x] Add `ClusterCrdtChanges` and authoritative document methods to store
  adapters with migrations for SQLite and PostgreSQL.
- [x] Persist authoritative documents with cluster mutations and hydrate/load
  them in cluster sync, replacement and event-replay paths.
- [x] Record ADR-025 and update review ledger, module docs and changelog.
- [x] Run targeted cluster/migrations tests plus repository quality gates.
