# Spec 539 - Worker renewal operation identity

## Purpose and scope

Address R17-01 from the seventeenth deep code review. Worker renewals retain
their ownership generation, so two successive renewals of the same lease were
indistinguishable to cleanup/release. Delayed cleanup from an older failed
renewal could clear a newer successful renewal's ownership.

## Acceptance criteria

- `JobLease` carries a monotonic `renewal_revision` scoped to its acquisition
  generation; claim/takeover starts at 0 and every successful renewal advances
  it.
- PostgreSQL schema v15 adds `cluster_worker_leases.renewal_revision BIGINT NOT
  NULL DEFAULT 0`, preserving old-writer compatibility through the default.
- Renewal returns the committed `renewal_revision`; cleanup and release match
  job, owner, generation and renewal revision exactly.
- A delayed older lease release cannot clear a newer successful renewal.
- In-memory `InMemoryWorkerCoordinator` follows the same operation identity
  semantics and digest deliveries retain the renewed lease returned by
  `renew_digest_delivery`.
- Regression
  `tests/multi_node_postgres.rs::postgres_worker_renewal_advances_operation_identity_and_old_release_is_inert`
  covers successive renewals from old and current representations, stale
  release no-ops, exact release and generation reset.

## Design

`src/cluster/workers.rs` extends `JobLease`/`JobState`; PostgreSQL migration
15 adds the column; `src/cluster/postgres/workers.rs` increments the revision
inside the renewal UPDATE `RETURNING` row and matches it in cleanup/release.
Digest renewal stores the new lease in `DigestDelivery`.

## Verification

The schema-v7/v6 migration regressions updated to expect schema 15 and the
new column; required PostgreSQL multi-node tests pass.

## Residual limitations

Cleanup identity prevents older cleanup from touching a newer renewal; bounded
cleanup execution and workspace acquisition uncertainty are addressed by later
specs.
