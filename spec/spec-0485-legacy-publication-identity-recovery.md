# Spec 485 - Recover legacy and mixed-version PostgreSQL publication identities

## Purpose and scope

Correct R14-01: schema v8 introduced `cluster_event_publications` but did not
backfill identities for events already published by schema-v6/v7 nodes, and
the v8 publisher only searched the new table. A retained legacy event with a
pending `cluster_publications` row therefore caused every retry to violate
`cluster_events(workspace_id, publication_id)`, turning ordinary clustered
requests into permanent `503` responses. The same conflict applied to an
older node that published after a newer node installed the schema.

This spec adds schema migration v9 with a backfill, runtime discovery of
legacy retained events, an explicit recovery policy when a pending legacy
event was already evicted, and PostgreSQL/server regression coverage.

## Reproduced failure sequence

1. A schema-v7 node commits workspace documents and a pending durable
   publication.
2. Its event publication commits an event row with `publication_id`, then the
   node stops before acknowledging/deleting the pending row.
3. A schema-v8 node migrates the database and retries the pending publication.
4. The identity table has no row, so it allocates a new sequence and attempts
   to insert the same `publication_id` into `cluster_events`, receiving
   SQLSTATE `23505`; the pending row remains and request dispatch fails `503`.
5. If the retained event was evicted before migration, retrying allocates a
   different sequence/event instead of recovering idempotently.

## Acceptance criteria

- Migration v9 backfills an identity for every retained `cluster_events` row
  with a non-null `publication_id`, preserving its original sequence.
- Retrying a pending legacy publication through `WorkspaceServer` returns a
  successful response, acknowledges the pending row, keeps the original
  published event and does not advance `last_seq`.
- A schema-v7 node publishing after v9 is installed is discovered by the new
  node at retry time: the new node returns the retained event's sequence and
  records the identity without duplicating the event or consuming a sequence.
- A pending legacy publication whose event was already evicted before
  migration follows the explicit policy **republish once with the same
  publication id and current sequence, then acknowledge**. This preserves
  at-least-once delivery when the old event never committed, while accepting
  the unavoidable duplicate-delivery ambiguity when an evicted event had been
  delivered before migration.
- Existing new-publication identity and event-retention behavior is retained.

## Design and implementation

- `src/store/postgres.rs`: schema version 9 executes
  `INSERT INTO cluster_event_publications (...) SELECT ... FROM cluster_events
  WHERE publication_id IS NOT NULL ON CONFLICT DO NOTHING` under the migration
  advisory transaction lock.
- `src/cluster/postgres.rs::PostgresSharedAdapters::publish_envelope` checks
  the identity table first, then looks up an existing retained
  `cluster_events` row by `(workspace_id, publication_id)`. If found, it
  records the identity and returns that sequence under the workspace advisory
  lock shared with legacy publishers. Only when both lookups miss does it
  allocate a new sequence and insert both rows.
- Alternatives considered:
  - *One-time backfill only*: rejected because an older node can publish
    between schema application and later retries; runtime discovery handles
    the rolling window.
  - *Ignore or delete unmatched pending rows*: rejected because it loses the
    only durable publication intent and hides delivery.
  - *Keep row only in identity table forever*: rejected for this spec because
    retention policy is addressed separately (spec 497/R14-10).

## Tests (red before implementation, green after)

- `tests/multi_node_postgres.rs::postgres_legacy_publication_identity_migrates_and_recovers_through_server`
  - Drops the v8/v9 schema state, seeds a v7-style retained event plus pending
    publication, reopens the store (migration v8/v9), verifies mapping, and
    drives two authenticated `/api/pages` requests through a clustered
    `WorkspaceServer`; asserts `200`, empty pending queue, unchanged sequence
    and one retained event.
  - Inserts a late legacy event after v9 and calls `publish_record`; asserts
    the original sequence and a recorded identity.
  - Inserts a pending publication with no retained event; asserts the next
    request succeeds, publishes one event at the next sequence and clears the
    pending row.
- Expected failure before the fix: duplicate key/`503` on the first request
  path and a different sequence after eviction for the late/missing cases.

## Verification

- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_legacy_publication_identity_migrates_and_recovers_through_server -- --test-threads=1`
  with a disposable PostgreSQL 16 container passed (1 passed).

## Remaining limitations

- The evicted-legacy ambiguity cannot be solved without a durable event log or
  an external acknowledgement protocol; the at-least-once policy is now
  explicit and documented.
- Publication identity retention remains unbounded until spec 497 defines and
  implements the retention contract.
- The full Docker rolling rehearsal is updated and run in spec 494.
