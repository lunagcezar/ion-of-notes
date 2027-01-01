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

## Amendment (spec 0692)

After the R20 stabilization fixes (idempotent mutation responses, consistent
catalog snapshots and shared persistence receipts), the persistence ports still
reference root-owned `CollabState` and cluster coordination value types. The
cluster mutation identity/outcome contract now lives in `ion-server` and is
re-exported by `src/cluster/mutations.rs`; this is the first compiler-enforced
step toward the boundary needed before extracting `ion-storage`. Extraction
remains deferred until collaboration state and sync DTOs move behind a stable
crate boundary; SQLite/PostgreSQL/Redis adapters stay in the root crate.


## Amendment (spec 0710, R21 storage re-evaluation)

R21 confirmed that the remaining risk is transactional coordination, not file
layout. Specs 0697/0700/0702 moved atomic mutation outcomes, unified
idempotency identity and bounded receipt retention into the existing
`SnapshotStore`/`ClusterDocumentStore` contracts; the SQLite, PostgreSQL and
memory adapters now share a conformance suite (spec 0706).

The decision remains **not to extract `ion-storage` yet**. Before a physical
crate split, the following contracts must be stable together:

- one adapter-neutral transactional mutation API (effect, revision, outcome
  and receipt in one commit);
- shared revision/ownership and lease semantics across cluster and standalone
  stores;
- a common error taxonomy and retention/lifecycle policy for durable receipts;
- reusable conformance suites exercised against every adapter.

Until then SQLite/PostgreSQL/Redis adapters remain in the root crate behind the
existing ports, and `ion-server` continues to own coordination DTOs. Extraction
should be revisited only after these invariants are exercised in production-like
recovery rehearsals.


## Amendment (2026-07-01, R29 / spec 0770 and 0775)

The R29 review again recommended deferring extraction of `ion-storage` until
transactional snapshot/outcome semantics and failure matrices are stable. The
decision remains **deferred**. This cycle split the existing persistence
coordinator internally (`src/server/persistence/{mod,outcomes,snapshots}.rs`)
and added a shared transactional conformance contract exercised by SQLite and
opt-in PostgreSQL. Extraction criteria remain: one stable adapter contract
across memory/SQLite/PostgreSQL, atomic snapshot+outcome persistence, bounded
retention/maintenance and no root-crate-only lifecycle dependencies.
