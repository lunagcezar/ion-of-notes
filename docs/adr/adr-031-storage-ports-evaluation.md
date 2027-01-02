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

## Amendment (2027-01-01, R30 / specs 0787–0794)

The R30 cycle split the persistence coordinator internally into
`src/server/persistence/{mod,admission,worker,recovery,outcomes,snapshots}.rs`
without changing the public port boundary, and expanded the shared
transactional conformance contract to collaboration round trips, preserved
outcomes and scoped page/block writes exercised by SQLite by default and
PostgreSQL in the opt-in target.  The decision remains **not to extract
`ion-storage` yet**: adapters still depend on root-owned collaboration and
cluster coordination DTOs, and extraction criteria remain one stable
adapter-neutral transactional mutation contract, consistent retention and
lifecycle semantics, shared error taxonomy and conformance coverage across
memory/SQLite/PostgreSQL.  R30 verified the current in-crate boundary with
SQLite/indexed defaults, real PostgreSQL/Redis external smoke and a real Restic
restore drill; physical Android, Windows-native and independent cryptographic
verification remain external release checks rather than reasons to split the
crate prematurely.


## Amendment (2027-01-01, R31 / specs 0795–0818)

R31 kept the persistence coordinator internal modules
(`src/server/persistence/{mod,admission,worker,recovery,outcomes,snapshots}.rs`)
and strengthened their shared contracts: one pending structural snapshot with
failure-blocked dependents, explicit full-snapshot structural persistence,
shared `WorkspaceMutationPlan` scope resolution, centralized page edit-revision
advancement, structural conformance on SQLite/PostgreSQL and semantic
read-only verification before restore publication. External PostgreSQL/Redis,
real Restic and physical Linux+Android node failover rehearsals passed.

The decision remains **not to extract `ion-storage` yet**. The adapters still
own root collaboration and cluster coordination DTOs, and the R31 work shows
the valuable boundary is transactional behavior (snapshot/outcome atomicity,
revision bindings, recovery fencing, retention and verification) rather than
file layout. Extraction criteria remain one stable adapter-neutral
transactional mutation contract, shared revision/ownership semantics, common
error/retention lifecycle and conformance coverage across memory/SQLite/
PostgreSQL. Windows-native installation, independent cryptographic audit and
further rolling/recovery rehearsals remain external verification gaps, not
reasons to split the crate prematurely.


## Amendment (2027-01-01, R32 / specs 0819–0838)

R32 reinforced that the persistence boundary is defined by cross-cutting
guarantees rather than file layout. The batch added exact mutation-plan
confirmation scopes and digest-verified reconstruction, server-owned monotonic
edit revisions, ancestor-coherent restore and shared structural integrity
validation across mutation/restore/backup, semantic backup verification,
deferred PostgreSQL pool disposal outside Tokio runtime contexts, sequential
conformance across memory/SQLite/PostgreSQL, and artifact-bound operational
evidence.

The decision remains **not to extract `ion-storage` yet**. The extraction
preconditions now explicitly include: canonical mutation plan; monotonic
revisions; shared semantic validation; transactional conformance across
memory/SQLite/PostgreSQL; uncertain commit recovery; exact incremental-delta
versus full-snapshot equivalence; and runtime-safe adapter disposal. Until
those contracts are stable and exercised in release candidates, adapters stay
inside the root crate behind the existing ports.


## Amendment (2027-01-02, R33 / specs 0839–0858)

R33 kept the persistence adapters behind the existing ports and reinforced the
shared contracts rather than splitting files: one mutation admission pipeline
validates page parent/structural candidates and normalizes revisions/responses;
deleted-page edit revisions persist as tombstones; the shared 36-step
deterministic sequence now runs identically over memory, SQLite, HTTP and
opt-in PostgreSQL; and evidence binding validates protocol/status/checks,
sanitizes public logs/paths and publishes run prefixes atomically. The Docker
two-node rehearsal now proves periodic maintenance deferred-cleanup recovery,
publication-identity pruning, worker lease generation takeover and prolonged
full-cluster outage recovery.

The decision remains **not to extract `ion-storage` yet**. R33 again shows the
valuable boundary is transactional behavior (mutation admission, monotonic
identities, confirmation scopes, recovery/fencing, maintenance and bounded
evidence) rather than moving modules into a new crate. Extraction still
requires stable adapter-neutral mutation contracts, consistent recovery and
retention policies, and conformance across memory/SQLite/PostgreSQL;
Windows-native validation, independent cryptographic audit and environments
outside the recorded host remain external checks.
