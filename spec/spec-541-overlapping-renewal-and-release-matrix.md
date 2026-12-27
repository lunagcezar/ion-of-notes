# Spec 541 - Overlapping renewal, delayed release and reassignment regression matrix

## Purpose and scope

Complete R17-01 coverage across delayed explicit release, overlapping
renewals within one generation, equal expiration timestamps and ownership
reassignment for both PostgreSQL and the in-memory coordinator claiming the
same ownership semantics.

## Acceptance criteria

- In-memory coordinator: successive renewals advance `renewal_revision`;
  equal expiration timestamps remain distinguishable; older lease releases are
  inert; reassignment resets operation identity and old-period release is
  inert.
- PostgreSQL: three successive renewals preserve exact revision ordering;
  after forcing equal expiration timestamps, releases of the first three older
  representations do not clear the fourth; a delayed renewal validation that
  completes after expiry and reassignment does not clear the new owner
  generation.
- Tests inspect durable ownership and use database-clock/expiration polling as
  barriers rather than fixed sleeps where ordering matters.
- Regression tests:
  `tests/cluster.rs::in_memory_worker_renewal_identity_preserves_newer_operations_with_equal_expiry`,
  `tests/multi_node_postgres.rs::postgres_overlapping_renewals_equal_expiry_and_reassignment_preserve_ownership`.

## Design

Test-only matrix plus the operation identity implemented by specs 539-540.

## Verification

`cargo test --locked --no-default-features --test cluster in_memory_worker_renewal_identity_preserves_newer_operations_with_equal_expiry`
and the PostgreSQL multi-node test with `ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

The PostgreSQL equal-expiration case is established through an explicit SQL
timestamp update to isolate identity matching from clock precision.
