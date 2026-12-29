# Spec 481 - Durable publication identities beyond event retention

## Purpose and scope
Schema v8 stores publication identity to sequence mappings in `cluster_event_publications`, independent of retained event rows.

## Acceptance criteria
- Retrying a durable publication after its event row was evicted returns the original sequence and does not emit a new event.
- Publication deduplication survives event-log retention expiry.
- Adapter test republishes `publication-1` after eviction, gets original sequence 2 and unchanged latest sequence 5.

## Test scenarios
- Migration v8, PostgreSQL event publishing and in-memory publication map implemented; rolling rehearsal script asserts schema 8.

## Design and implementation

Schema v8 introduced `cluster_event_publications(workspace_id, publication_id,
seq)` and insert/lookup in the PostgreSQL publisher plus an in-memory
publication map. Spec 485 added schema v9 legacy backfill and runtime discovery
of retained rows written by older nodes; spec 494 added schema v10
`recorded_at_ms` and pending-aware bounded retention (ADR-026). The
thirteenth-review entry itself was one combined implementation batch; the
fourteenth-review corrections record individual reproduced sequences, design
alternatives and tests in specs 485, 492, 494 and 496.

## Test scenarios
- `postgres_legacy_publication_identity_migrates_and_recovers_through_server`
  covers v8/v9 backfill and retained late discovery.
- `postgres_shared_adapters_coordinate_leases_workers_events_and_content`
  covers event-eviction deduplication before identity retention.
- `postgres_publication_identity_retention_is_bounded_and_protects_pending`
  covers retention pruning and pending protection.

## Plan / tasks
- [x] Implement correction, regression coverage and documentation updates.
- [x] Extend with legacy/mixed-version recovery (spec 485) and bounded
  pending-aware retention (spec 494).
