# ADR-025 — Authoritative collaborative document generations

## Status

Accepted (2026-12-21, spec 461), refining the authoritative mutation and
delivery contract in [ADR-024](adr-024-authoritative-mutation-and-delivery.md).

## Context

ADR-024 made the database transaction the acceptance point for clustered
document mutations, but CRDT document state itself remained only in each node's
memory. Each node reconstructed a page document lazily or from its own prior
history. When one node performed a REST replacement without ever initializing
the page document, it carried no replacement update. A peer with an existing
history reconstructed its own generation, while the origin later lazily seeded
a different history from the new snapshot. Subsequent collaborative updates
had incompatible insertion histories and Yrs merged duplicated visible text;
the next peer edit could then persist that duplicated content to shared
storage.

The twelfth review reproduced the defect and requested an authoritative model
for collaborative document generations rather than another isolated reseeding
heuristic.

## Decision

1. **One authoritative document state per workspace page.** Clustered nodes
   persist the complete Yrs document state (all operations and history needed
   for convergence) in `cluster_crdt_documents`, keyed by workspace and page.
   This state is the source of truth for the collaborative generation.
2. **Atomic acceptance.** Authoritative CRDT state changes commit in the same
   `persist_cluster_documents` transaction as the workspace snapshot,
   collaboration state, durable publication event and optional mutation
   outcome. A document replacement and the workspace snapshot it describes
   cannot be accepted separately.
3. **Local caches are replaceable.** A node's in-memory `CrdtStore` is a cache.
   Before a cluster sync or update, a missing document loads from shared
   storage; a missing authoritative document seeds lazily from the current
   workspace and is persisted under the workspace lease. Remote change events
   and event-log reset recovery reload authoritative stored documents rather
   than constructing independent generations.
4. **History-preserving replacement preserved for returning clients.** REST
   replacement planning starts from the authoritative previous document and
   carries the exact replacement diff in `ChangeWithReseed`. The persisted
   document is the history-preserving generation, so clients holding older
   state vectors converge by applying deletions and insertions instead of
   merging duplicate baselines.
5. **Operational scope.** This decision is verified through the two-node
   in-process harness and SQLite/PostgreSQL adapter contracts. Production
   external multi-node operation remains pending independent deployment and
   operational rehearsal.

## Alternatives considered

- **Persist canonical generation snapshots only and force stale clients to
  reload.** Smaller history payloads, but it breaks returning-client
  convergence because the server cannot generate deletions for unknown old
  operation ids; it also changes existing client sync behavior.
- **Keep independent local reconstruction with stronger deterministic ids.**
  Rejected: deterministic identity cannot make two different histories
  compatible, as demonstrated by the missing-origin reproduction.
- **Persist authoritative Yrs document state (chosen).** Uses existing atomic
  cluster transaction and store adapters, guarantees exact shared operation
  histories across nodes and retries, and preserves returning-client
  convergence. Trade-off: document state grows with shared history and the
  cluster schema gains a documents table.

## Consequences

- SQLite schema version 4 and PostgreSQL schema version 5 add
  `cluster_crdt_documents`.
- Cluster document stores must implement load/list/persist document methods;
  snapshots and policy remain in existing adapters.
- Document state encoding and persistence occurs on cluster CRDT mutations;
  benchmarking and optimization of full-state encoding remain follow-up work
  (R12-09).
- Subsequent recovery and administrative fixes (specs 462+) build on the same
  atomic acceptance model.
