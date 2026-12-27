# Spec 529 - Bounded on-publish publication identity cleanup

## Purpose and scope

Address R16-03 from the sixteenth deep code review. The ordinary
`publish_envelope` transaction deleted every expired publication identity for
a workspace in one unbounded statement (observed deleting 3,500 rows), adding
tail latency to every publication.

## Acceptance criteria

- Ordinary publication cleanup deletes at most a small fixed batch
  (`PUBLICATION_PRUNE_ON_PUBLISH_BATCH = 64`) of expired identities per
  publish transaction.
- Cleanup remains pending-publication aware and preserves identities that
  still have a pending `cluster_publications` row.
- The delete query remains index-friendly and does not change event sequence
  or publication behavior.
- Regression
  `tests/multi_node_postgres.rs::postgres_publish_prunes_only_bounded_expired_identity_batch_and_preserves_pending`
  publishes against 3,500 expired identities and asserts each ordinary publish
  removes only a bounded batch while the pending identity survives.

## Design

`src/cluster/postgres/mod.rs` defines the shared bounded
`delete_expired_publication_identities` helper with `ORDER BY recorded_at_ms,
publication_id LIMIT`. `src/cluster/postgres/events.rs` uses the small
on-publish batch inside the publication transaction.

## Verification

The PostgreSQL multi-node suite with `ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Residual limitations

A backlog larger than one batch is drained by repeated publications and by
the separately bounded maintenance sweep (spec 530).
