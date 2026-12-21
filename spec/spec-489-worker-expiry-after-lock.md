# Spec 489 - Evaluate PostgreSQL worker ownership times after row-lock waits

## Purpose and scope

Correct R14-05: worker `renew` and `claim` read `clock_timestamp()` before
executing their row-locking update. If the update waited on another
transaction past the worker lease's expiry, the stale timestamp was used in
the `WHERE expires_at_ms > $now` predicate, so an expired worker could renew
its own generation or a claim could bypass the expiry check.

## Reproduced failure sequence

1. A worker claims `job` with a 500 ms lifetime (generation 1).
2. Another transaction holds the `cluster_worker_leases` row lock.
3. The worker calls `renew` while the lease is still valid; the update blocks.
4. The block lasts more than 500 ms; the blocking transaction ends.
5. The old implementation updated with the pre-wait timestamp and returned a
   renewed `JobLease`, reviving the expired ownership period.

## Acceptance criteria

- `PostgresSharedAdapters::renew` obtains the ownership row lock first, then
  reads database time, and returns `None` if the generation's ownership
  expired while waiting, was released, or was taken over by another worker.
- `claim` serializes per job and evaluates expiry against database time after
  locking the existing row. A claim blocked longer than the requested lifetime
  returns a lease whose expiry is calculated from fresh post-lock time.
- Released-generation retention from spec 477 remains intact: claims increment
  the retained generation, delayed release/renew from an older generation is
  inert, and reacquisition yields a newer generation.
- `owner` uses database expression time when reporting active ownership.
- Existing worker replacement/expiry tests remain green.

## Design and implementation

- `claim`: acquires `pg_advisory_xact_lock(1, hashtext(job_id))` to serialize
  job inserts/updates, selects the existing row `FOR UPDATE`, then calls
  `db_now_ms`. New rows get generation 1; existing rows are updated with
  generation + 1 when the previous owner is the same worker, empty, or expired
  according to fresh database time. Otherwise no takeover occurs.
- `renew`: selects the row `FOR UPDATE`, reads `db_now_ms` after the lock, and
  requires non-empty matching owner/generation with `expires_at_ms > now`
  before extending expiry from the fresh time.
- `owner`: filters with
  `expires_at_ms > (extract(epoch FROM clock_timestamp()) * 1000)::bigint`.
- `release` remains a generation- and owner-conditioned update so delayed old
  releases cannot affect newer ownership.

Alternatives considered:
- *Inline `clock_timestamp()` in the current `UPDATE ... WHERE`*: catches some
  cases, but explicit row locking plus one fresh timestamp keeps claim/renew
  semantics clear and testable and avoids a separate pre-lock read.
- *Deleting expired rows*: rejected; spec 477 requires retaining generation
  history.

## Tests (red before implementation, green after)

`tests/multi_node_postgres.rs::postgres_worker_ownership_times_are_evaluated_after_row_lock_waits`:

1. Claims generation 1 with 500 ms TTL, locks the row externally, blocks a
   renewal for 700 ms, releases the lock, and asserts `renew` returns `None`
   and `owner` reports no active owner.
2. Blocks a generation-2 claim with a 500 ms requested lifetime for 700 ms,
   releases the lock, and asserts the returned lease has generation 2, a
   positive remaining lifetime, and expiry within fresh post-lock time + TTL.
3. Asserts previous-generation renew/release and post-release reclaim behavior,
   including latest-generation ownership remaining intact.

Before the implementation, step 1 returned `Some(JobLease { generation: 1 })`
and step 2's expiry was calculated from the pre-wait timestamp.

## Verification

- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_worker_ownership_times_are_evaluated_after_row_lock_waits -- --test-threads=1`
  passed against disposable PostgreSQL 16.
- Existing `postgres_shared_adapters_coordinate_leases_workers_events_and_content`
  remains the regression for generation retention and delayed stale operations.

## Remaining limitations

- Worker result application still relies on each caller checking renewal
  before committing background effects; this spec makes the coordinator return
  the correct validity decision under contention, not a distributed
  exactly-once result protocol.
- Worker operations do not yet have a caller-supplied timeout budget like
  workspace acquisition (spec 490).
