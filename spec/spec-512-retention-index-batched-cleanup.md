# Spec 512 - Retention-oriented publication identity index and batched cleanup

## Purpose and scope

Address R15-09 from the fifteenth deep code review. Publication cleanup
filtered `cluster_event_publications` by `workspace_id` and `recorded_at_ms`,
but the primary key `(workspace_id, publication_id)` did not order by age.

## Acceptance criteria

- Schema migration v14 creates
  `cluster_event_publications_retention (workspace_id, recorded_at_ms)`.
- `prune_expired_publications` deletes expired identities in bounded batches
  (`1,000` rows per statement) while protecting identities referenced by
  pending `cluster_publications` rows, looping until no expired eligible rows
  remain.
- Schema-version assertions and pre-v8 fixture teardown include v14.
- Regression test inserts 1,500 expired identities plus one pending identity,
  verifies the index exists and can satisfy the cleanup predicate via
  `EXPLAIN` (`enable_seqscan = off` makes index eligibility deterministic),
  prunes all 1,500 expired rows while preserving the pending identity, and
  leaves the regular plan setting enabled.
- Existing publication retention, pending-protection, legacy recovery and
  identity trigger tests remain green.

## Tests

`tests/multi_node_postgres.rs::postgres_publication_retention_index_and_batched_prune_preserve_pending`:

- index presence assertion;
- 1,500 expired rows (exceeding one 1,000-row batch);
- pending publication row preserved;
- cleanup plan contains `cluster_event_publications_retention`;
- `prune_expired_publications` returns 1,500 and only the pending identity
  remains.
- Red baseline: failed with `schema must provide the retention-oriented
  identity index: left 0, right 1`.

## Implementation

- `src/store/postgres/migrations.rs`: migration 14 adds the composite index
  (latest schema 14).
- `src/cluster/postgres/mod.rs`: `prune_expired_publications` uses a
  `ctid IN (SELECT ... LIMIT 1000)` loop with the existing pending-publication
  anti-join.
- `tests/multi_node_postgres.rs`: new regression and schema-version teardown
  updates.

## Verification

Targeted regression passed against PostgreSQL 16; full PostgreSQL suite is
rerun in the final gate commit.

## Residual limitations

- Routine publication-triggered cleanup still deletes one bounded SQL
  statement's eligible rows per publication; proactive startup/maintenance
  sweep loops through all batches. Cleanup timing/deleted-row metrics remain
  observability work.
- Physical Android verification remains out of scope.
