# Spec 507 - Compatible publication identity timestamps and zero repair

## Purpose and scope

Fix R15-03 from the fifteenth deep code review. Schema v10 added
`cluster_event_publications.recorded_at_ms BIGINT NOT NULL DEFAULT 0`, so a
still-running schema-v8/v9 writer inserting only `(workspace_id,
publication_id, seq)` creates an identity that appears older than the
retention horizon and is pruned immediately.

## Acceptance criteria

- Schema migration v12 changes `recorded_at_ms` to default to PostgreSQL
  `clock_timestamp()` milliseconds and repairs existing zero-valued rows.
- A previous-schema writer inserting an identity without `recorded_at_ms`
  receives a positive current timestamp.
- Normal publication cleanup immediately after such an insert keeps the
  identity while it is within the configured retention horizon, even when a
  newer event evicts the retained event row.
- Retry within the horizon returns the original sequence; retry after the
  horizon follows the documented at-least-once/republish policy.
- Pending publications remain protected from cleanup after repair.
- Schema version assertions move to v12; migration from pre-v7 shape re-runs
  all newer migrations cleanly.

## Tests

`tests/multi_node_postgres.rs::postgres_old_writer_publication_identity_receives_retention_timestamp_and_repair`:

- direct old-writer-shaped identity insert omitted `recorded_at_ms` → positive
  timestamp;
- new event with capacity 1 evicts old event while old identity survives;
- retry returns sequence 1;
- zeroed identity + migration 12 re-open repairs to positive value;
- pending identity survives aggressive retention prune.
- Red baseline: failed immediately with `database default must give a positive
  retention timestamp, got 0`.

## Implementation

- `src/store/postgres/migrations.rs` bumps latest schema to 12 and adds the
  column default and `WHERE recorded_at_ms = 0` repair.
- `tests/multi_node_postgres.rs` updates schema-shape setup/version assertions
  to include migration 12.

## Verification

Targeted PostgreSQL test passed after implementation; full PostgreSQL suite
rerun before final documentation commit.

## Residual limitations

- This handles omitted timestamps; late legacy event identity registration
  during mixed-version operation is handled by spec 508's database trigger.
- Physical Android verification remains out of scope.
