# ADR-026 - Publication identity retention and recovery policy

## Status

Accepted (2026-12-21, spec 494), refining the durable publication identities
introduced by ADR-024/ADR-025 and spec 481; extended for mixed-version writers
by specs 507-508, 512 and 523.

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
3. **Lazy pruning on publication plus proactive sweep.** PostgreSQL deletes
   expired unprotected identities in the same transaction as a new publication,
   using database time (`clock_timestamp()`), and the startup/maintenance sweep
   deletes in bounded 1,000-row batches. Schema migration v10 records
   `recorded_at_ms` for existing and new rows; v12 defaults it to database
   `clock_timestamp()` and repairs zero rows; v14 adds the
   `(workspace_id, recorded_at_ms)` retention index (specs 507, 512).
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
7. **Mixed-version writer capture (schema v13).** A database trigger on
   `cluster_events` INSERT registers the identity for any non-null
   `publication_id` with `ON CONFLICT DO NOTHING` and uses the v12 timestamp
   default (spec 508). Thus older writers that omit `recorded_at_ms` or never
   touch `cluster_event_publications` still create usable, eviction-resistant
   identities.

### Mixed-version compatibility window

| Writer / history state | Behaviour after current schema v16 |
| --- | --- |
| Schema v8/v9 writer inserts identity with `(workspace_id, publication_id, seq)` only | `recorded_at_ms` receives current database time from v12 default; retention keeps it for the horizon |
| Schema v7/v8 writer inserts `cluster_events` without an identity row | v13 trigger registers `(workspace_id, publication_id, seq)` with default timestamp; pending guard keeps it while unacknowledged |
| Older writer publishes after migration, event evicted before retry | Identity already captured by trigger; retry returns original sequence (specs 508, 518) |
| Event evicted **before** migration with no identity | Documented at-least-once policy: pending row is republished once under the same publication ID (spec 485) |
| Old server image restarted against newer schema | Fails closed with `database schema version <N> is newer than supported version <old>`; replace old nodes in rolling order instead of restarting them |
| Recorded Docker rolling rehearsal | Last recorded schema 6→16 (2026-12-27, commit `850af42`, PostgreSQL 16.16, Redis 7.4.12, artifact `target/rolling-migration/summary.json`); schema 12-16 windows above are integration/migration-shape verified and included in that full Docker rehearsal. Earlier schema 6→14 at `df73755` remains historical evidence |

### Alternatives considered

| Model | Benefit | Trade-off |
| --- | --- | --- |
| Permanent identity retention | Simple retry semantics | Unbounded PostgreSQL/memory growth (rejected) |
| Immediate time-only deletion | Simple cleanup | Can delete identities for still-pending publications (rejected) |
| Pending-aware time horizon (chosen) | Predictable storage with unresolved work safe | Requires explicit retry-horizon documentation |
| Consumer-progress acknowledgements | Precise lifetime | Additional coordination protocol; not needed for current outbox |

## Consequences

- Schema version 10 adds `recorded_at_ms`; v12 adds the execution-time default
  and zero repair; v13 adds the event-insert identity trigger; v14 adds the
  retention index; v15 adds unrelated worker renewal operation identity
  `renewal_revision`; v16 adds the unrelated durable deferred ownership
  cleanup table (latest schema 16; retention policy itself is unchanged since
  v14).
- PostgreSQL integration tests assert expired unprotected identities are
  pruned while pending identities survive; in-memory tests assert both time
  and count bounds.
- Retry guarantees past the horizon are explicitly at-least-once; operators
  must configure the horizon to exceed their outbox retry policy.
- Identity table growth is bounded by the publication rate over the horizon
  plus outstanding pending publications.
