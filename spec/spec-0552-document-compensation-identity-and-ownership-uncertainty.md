# Spec 552 - Document compensation identity and ownership uncertainty

## Purpose and scope

Record the seventeenth-review ownership/compensation contract in the owning
documents so future changes do not rely on a generation-only identity or treat
failed cleanup as a harmless side effect. Document worker renewal operation
identity (schema v15), the bounded shared cleanup contract, deferred
workspace-cleanup uncertainty/recovery, and maintenance discovery/budget
behavior without rewriting historical dated rehearsal evidence.

## Acceptance criteria

- `docs/data-model.md` documents schema v15's
  `cluster_worker_leases.renewal_revision`, full cleanup/release identity
  (`job_id`, `owner`, `generation`, `renewal_revision`), old-writer default,
  `CleanupOutcome` classification and the bounded deferred workspace cleanup
  queue with TTL fallback.
- `docs/architecture.md` reflects current schema v15 and summarizes bounded
  compensation, deferred recovery and paged/budgeted maintenance discovery.
- `docs/requirements.md` (NFR-24) records the seventeenth-review behavior and
  its explicit residual scope, including that the last recorded Docker rolling
  rehearsal remains schema 6→14 while v15 is integration verified.
- `docs/operations/multi-node.md` and `docs/operations/deployment.md` reconcile current schema v15,
  migration/verification levels, 47 opt-in PostgreSQL scenarios, cleanup
  metrics, deferred cleanup recovery, bounded startup maintenance and failure
  handling while preserving the recorded 2026-12-27 schema 6→14 evidence as
  historical evidence.
- `docs/glossary.md` defines worker renewal operation identity, bounded
  ownership cleanup, deferred ownership cleanup and maintenance budget.

## Design

Documentation-only change in the owning documents; no production behavior
changes.

## Verification

`cargo test --test docs` passes link, table, Mermaid, index and ledger checks.
The documents consistently distinguish current schema v15 (PostgreSQL
integration verified) from the last recorded Docker rolling rehearsal (schema
6→14 at `df73755`).
