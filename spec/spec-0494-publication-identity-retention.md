# Spec 494 - Bounded publication identity retention and pending protection

## Purpose and scope

Address R14-10: durable publication identities introduced by spec 481 were
retained forever in PostgreSQL (`cluster_event_publications`) and in memory
(`InMemoryEventBus.publications`). Ordinary time-based deletion would
reintroduce duplicate-or-lost publication ambiguity if an identity were
removed while its durable pending publication row still existed. This spec
establishes an explicit retry-horizon contract, schema v10 timestamp metadata,
pending-aware pruning, bounded in-memory storage, and tests.

## Policy (ADR-026)

- Default retry horizon: **7 days**, configurable with
  `ION_OF_NOTES_CLUSTER_PUBLICATION_RETENTION_MS` or adapter test/tuning
  builders.
- PostgreSQL never prunes an identity while a matching pending row exists in
  `cluster_publications`.
- Pruning runs lazily in the publishing transaction using database time, so no
  unbounded background sweep is needed. Once pruned, a retry is a new
  publication (at-least-once across the horizon boundary).
- In-memory identities use the same default horizon plus a hard identity count
  cap (`max(capacity*16, 1024)` default), bounding process memory.
- Backups include pending rows and identities together; process-local
  in-memory identities do not survive restart.

Full decision and alternatives: [ADR-026](../docs/adr/adr-026-publication-identity-retention.md).

## Acceptance criteria

- Schema migration v10 adds `recorded_at_ms` to
  `cluster_event_publications`, initializing existing identity rows to current
  database time and defaulting new rows.
- A published publication identity older than the configured horizon is
  removed when a later publication runs, provided no pending publication row
  references it.
- A pending publication's identity is retained past the horizon and is pruned
  only after the pending row is acknowledged/removed and the horizon elapses.
- In-memory identities expire by retention and are evicted oldest-first when
  the configured identity count limit is exceeded; recent identities remain
  deduplicated.
- Existing event-eviction identity deduplication tests (spec 481), legacy
  backfill tests (spec 485), and subscription reset tests (spec 492) remain
  green with schema v10.

## Design and implementation

- `src/store/postgres.rs`:
  - `latest` schema version 10; migration adds `recorded_at_ms BIGINT NOT NULL
    DEFAULT 0`, backfills zeros with `clock_timestamp()` and records migration
    description.
  - Migration tests reset/assert version 10; legacy simulation deletes v8-10
    migration rows.
- `src/cluster/postgres.rs`:
  - `PostgresSharedAdapters` holds `publication_retention_ms` from env
    (default 7 days) with `with_publication_retention(Duration)`.
  - Identity inserts (active publication and legacy retained-event discovery)
    set `recorded_at_ms` from database `clock_timestamp()`.
  - After event insertion/eviction, `publish_envelope` computes the cutoff
    with `db_now_ms` and deletes expired identities with a `NOT EXISTS`
    guard on `cluster_publications` in the same transaction.
- `src/cluster/events.rs`:
  - `WorkspaceLog.publications` stores `(seq, Instant)`.
  - `InMemoryEventBus` has `publication_retention` (default 7 days) and
    `publication_identity_limit` (default `max(capacity*16, 1024)`), builders
    `with_publication_retention` and `with_publication_identity_limit`.
  - `prune_publications` removes expired entries and oldest-by-sequence
    overflow; pruning runs before lookup and immediately after insertion so
    the bound is never exceeded.
- Documentation/ADR: `docs/adr/adr-026-publication-identity-retention.md`.

### Alternatives considered

- *Permanent retention*: simplest but unbounded; rejected by R14-10.
- *Fixed time deletion without pending check*: can drop an unacknowledged
  publication's identity; rejected.
- *Consumer-progress acknowledgement protocol*: more precise but adds a new
  coordination protocol beyond current outbox needs; documented as future.

## Tests (red before implementation, green after)

- `tests/multi_node_postgres.rs::postgres_publication_identity_retention_is_bounded_and_protects_pending`
  - Uses 30 ms retention, publishes `pending` (seq 1), inserts a matching
    `cluster_publications` row, publishes `expired` (seq 2), waits 60 ms,
    publishes `fresh` (seq 3), and asserts the identity table contains
    `[pending, fresh]` in sequence order (`expired` pruned, pending retained).
  - Deletes the pending row, waits 60 ms, publishes `fresh2` (seq 4), and
    asserts the pending identity is now pruned and only `fresh2` remains.
- `tests/cluster.rs::in_memory_publication_identities_are_bounded_by_time_and_count`
  - With 1 ms retention, publishes `old`, waits 5 ms, publishes `trigger`, and
    asserts retrying `old` allocates a new sequence (expired identity).
  - With identity limit 2, verifies oldest eviction and that a recent identity
    still deduplicates while an evicted one becomes a new publication.
- Existing identity-after-event-eviction test proves default 7-day retention
  still satisfies idempotency beyond event-log retention.

## Verification

- `cargo test --locked --no-default-features --test cluster in_memory_publication_identities_are_bounded_by_time_and_count`
  passed.
- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_publication_identity_retention_is_bounded_and_protects_pending -- --test-threads=1`
  passed against disposable PostgreSQL 16.

## Remaining limitations

- In-memory identities cannot consult the PostgreSQL pending-publication table;
  the in-memory adapter relies on its retention horizon and count bound, and
  process restart clears identities by design.
- Pruning is lazy on publication; a workspace that stops publishing never
  removes old identity rows until its next publication (bounded by no new
  growth, but not proactively vacuumed).
- Operators must set the retention horizon above their outbox retry window.
