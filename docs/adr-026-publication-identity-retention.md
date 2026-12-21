# ADR-026 - Publication identity retention and recovery policy

## Status

Accepted (2026-12-21, spec 494), refining the durable publication identities
introduced by ADR-024/ADR-025 and spec 481.

## Context

Durable publications are stored as rows in `cluster_publications` and mapped
to their original event sequence in `cluster_event_publications` (schema v8,
backfilled by v9). Event rows in `cluster_events` are bounded by the event
capacity, but the identity map previously grew forever in both PostgreSQL and
the in-memory event bus (R14-10). Removing identities immediately would
recreate the duplicate-versus-lost-publication ambiguity from R13-10, while
keeping them forever grows storage without a documented retry contract.

## Decision

1. **Contractual retry horizon.** A publication identity is retained for a
   configurable horizon after it is recorded, defaulting to **7 days**
   (`ION_OF_NOTES_CLUSTER_PUBLICATION_RETENTION_MS`, milliseconds). Consumers
   and durable outbox workers must retry within this horizon; once an identity
   is pruned, a later retry of the same publication ID is treated as a new
   publication. At-least-once delivery is the contract across that boundary.
2. **Pending publications are always protected.** PostgreSQL pruning never
   deletes an identity while a matching row exists in `cluster_publications`
   (`NOT EXISTS` guard). An unacknowledged publication therefore remains
   idempotent regardless of its age.
3. **Lazy pruning on publication.** PostgreSQL deletes expired unprotected
   identities in the same transaction as a new publication, using database
   time (`clock_timestamp()`); no unbounded sweep or separate worker is needed.
   Schema migration v10 records `recorded_at_ms` for existing and new rows.
4. **In-memory bounds.** `InMemoryEventBus` applies the same default horizon
   and additionally caps retained identities (default `max(capacity*16, 1024)`)
   so local/test processes are bounded even without an external pending store.
   Adapters expose builders for deterministic tests and tuning.
5. **Backup and restore.** PostgreSQL backups include both
   `cluster_publications` and `cluster_event_publications`; restoring a backup
   preserves identities and pending rows together. In-memory identities are
   process-local and do not survive restart by design.
6. **Administrative recovery.** When an identity was pruned before a delayed
   retry (or a legacy event was evicted before migration), the pending row
   remains the source of intent and is republished once under the same
   publication ID (spec 485). Operators can recover by allowing the outbox
   worker to retry or by restoring a backup; no implicit deletion of pending
   rows is performed.

### Alternatives considered

| Model | Benefit | Trade-off |
| --- | --- | --- |
| Permanent identity retention | Simple retry semantics | Unbounded PostgreSQL/memory growth (rejected) |
| Immediate time-only deletion | Simple cleanup | Can delete identities for still-pending publications (rejected) |
| Pending-aware time horizon (chosen) | Predictable storage with unresolved work safe | Requires explicit retry-horizon documentation |
| Consumer-progress acknowledgements | Precise lifetime | Additional coordination protocol; not needed for current outbox |

## Consequences

- Schema version 10 adds `recorded_at_ms` to `cluster_event_publications`.
- PostgreSQL integration tests assert expired unprotected identities are
  pruned while pending identities survive; in-memory tests assert both time
  and count bounds.
- Retry guarantees past the horizon are explicitly at-least-once; operators
  must configure the horizon to exceed their outbox retry policy.
- Identity table growth is bounded by the publication rate over the horizon
  plus outstanding pending publications.
