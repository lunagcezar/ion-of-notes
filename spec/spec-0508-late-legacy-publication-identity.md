# Spec 508 - Preserve late legacy publication identities across event eviction

## Purpose and scope

Fix R15-04 from the fifteenth deep code review. A previous-version node can
write directly into `cluster_events` after the new schema is installed. If
its retained event is evicted before the new node discovers it, the pending
publication lost its original sequence and was republished under a new one.

## Acceptance criteria

- Schema migration v13 installs a trigger on `cluster_events` INSERT that
  registers `(workspace_id, publication_id, seq)` in
  `cluster_event_publications` for non-null publication ids, using the v12
  default recording timestamp.
- Trigger registration uses `ON CONFLICT DO NOTHING`, so current-writer
  explicit identity rows and retries remain compatible.
- A previous-schema event insert with a durable pending publication row keeps
  its identity after newer publications evict the event; retry through
  `publish_record` returns the original sequence and does not allocate a new
  one.
- Existing legacy migration/recovery and pre-v8 shape tests still pass after
  updating their schema-shape fixtures to drop the trigger/function and
  include migrations through v13.
- Schema assertions move to v13.

## Tests

`tests/multi_node_postgres.rs::postgres_late_legacy_publication_identity_survives_event_eviction`:

- old-node event insert without identity table insert → trigger creates
  identity for seq 1;
- newer publication with capacity 1 evicts the legacy event;
- pending identity survives cleanup;
- retry returns seq 1 while latest sequence remains 2.
- Red baseline: failed with `registered left 0, right 1`.
- Existing `postgres_legacy_publication_identity_migrates_and_recovers_through_server`
  and `postgres_schema_v7_migrates_v6_content_rows_and_keeps_old_writers_compatible`
  pass after migration-shape updates.

## Implementation

- `src/store/postgres/migrations.rs` adds migration 13 with
  `cluster_event_publication_identity()` and the `AFTER INSERT` trigger.
- `tests/multi_node_postgres.rs` updates pre-v8 fixtures to remove the trigger
  and function when rebuilding older schema shapes.

## Verification

Targeted new test and the two affected legacy/migration tests passed.

## Residual limitations

- Events evicted **before** migration cannot be recovered from the event row;
  the documented at-least-once republish-once policy remains for that case.
- Process-level mixed-version rehearsal is expanded by spec 518; physical
  Android verification remains out of scope.
