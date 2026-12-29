# ADR-031 — Storage ports organization and `ion-storage` evaluation

## Status

Accepted (2026-12-29, spec 0658).

## Context

R19 proposed evaluating extraction of `ion-storage`. The persistence ports
(`WorkspaceStore`, `CollabStore`, `SnapshotStore`, `ClusterDocumentStore`,
`RateLimitStore`) currently reference root-owned `CollabState` and cluster
coordination DTOs (`ClusterWriteContext`, `ClusterPublication`,
`ClusterMutationOutcome`, `ClusterWriteScope`). JSON, SQLite and PostgreSQL
adapters implement those ports and share history validation in `src/store.rs`.

## Decision

1. Consolidate all persistence port traits and cluster snapshot DTOs into
   `src/store/ports.rs` with a single `store` facade re-export. Adapters keep
   their existing public paths; no behavioral change.
2. Do **not** create `ion-storage` yet. Its ports cannot be extracted cleanly
   until the collaboration state and cluster coordination value types have
   their own compiler-enforced boundary (server/sync extraction). Extracting
   now would require a facade or dependency cycle and would not improve
   coupling.
3. Re-evaluate `ion-storage` after `ion-server`/sync boundaries stabilize
   (spec 0659 and later): move pure port traits with model/contract DTOs,
   keep concrete SQLite/PostgreSQL/Redis adapters in their own infrastructure
   crates only when their dependencies and deadlines permit.

## Consequences

- Persistence contracts have one documented home and remain swappable behind
  the same traits.
- No adapter rewrite risk is introduced by this spec.
- The architecture guard checks that ports stay free of UI/eframe/HTTP
  dependencies.
