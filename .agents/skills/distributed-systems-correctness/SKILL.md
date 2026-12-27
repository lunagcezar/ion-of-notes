---
name: distributed-systems-correctness
description: Design, review and test distributed ownership, fencing, consistent snapshots, idempotency, lease deadlines, concurrent initialization and real-adapter failure interleavings. Use when code coordinates writers across processes or claims to isolate, order or deduplicate durable state.
---

# Distributed systems correctness

Use this skill for multi-node servers, background workers, coordination leases,
shared event logs, realtime fan-out or any adapter that claims ownership,
isolation, ordering or idempotency.

## Core questions

1. **What is the final durable acceptance point?** Validation of a lease,
   token, revision or ownership must occur inside the same transaction that
   writes application data, outcomes and publications. A coordinator-level
   check alone is insufficient.
2. **Can an expired writer still commit?** Carry a fencing token and expected
   durable revisions through every mutation and CRDT/document write. Reject
   stale tokens atomically before commit; reject after waiting on locks too.
3. **Do concurrent readers see one commit?** Load mutually dependent metadata,
   rows and history through one repeatable-read transaction. Prefer a combined
   snapshot port over separate loads.
4. **Are ownership generations never reused?** Keep released ownership rows or
   a monotonic sequence/token so delayed release or renewal from an old period
   cannot affect a newer lease.
5. **Does the timeout cover every blocking stage?** Pool checkout, database or
   network connect, lock acquisition, retries and commit checks all consume the
   same deadline. Use a monotonic local clock for elapsed deadlines.
6. **Whose clock decides expiry?** Shared store time is authoritative for
   lease/worker expiry; individual node wall clocks are only a hint.
7. **Are discontinuities explicit?** Event subscriptions and replay must signal
   a reset/history gap instead of silently skipping events. Durable
   idempotency identities must outlive event retention when retries can arrive
   later.
8. **Is initialization idempotent under concurrency?** Lock and initialize
   missing shared state transactionally so simultaneous starters agree on one
   identity and state.
9. **Are integrations actually running?** Optional external suites must report
   skipped explicitly and fail when a required gate is requested without its
   configuration. A green test that returned early is not verification.
10. **Will it still work across versions?** Additive migrations must be
    readable/writable by the old node during rolling replacement; rehearse the
    old image against the new schema and document fail-closed restart behavior.

## Ownership, time and migration lessons

### A. Test migration of unfinished operations

Before accepting a migration, initialize the previous schema with outstanding
work, partially delivered operations and pending acknowledgements. Verify that
the new version resumes each operation correctly. Backfill durable identity
tables and also discover rows an older node writes after the new schema is
installed.

### B. Validate time after blocking

A timestamp captured before a blocking database operation can become obsolete.
Evaluate time-sensitive ownership conditions (lease expiry, worker renewal,
attempted takeover) only after obtaining the required row locks, using
authoritative store time. Test both a hold shorter and longer than the TTL.

### C. Test multiple writers within one ownership period

Lease fencing and expected-revision checks are separate guarantees. Verify that
two operations sharing one otherwise valid lease token and expected revision
cannot both commit: lock expected-revision rows before validating or use
conditional updates, and prove the rejected operation leaves no document,
publication or mutation-outcome effect. Include collaboration-only writes.

### D. Verify initialization against an active system

Test fresh empty-database initialization, concurrent initializers and startup
while another process commits changes. A repeatable-read snapshot must be
established after any initialization lock wait; do not read initialization
state under a lock-holding transaction whose snapshot predates the wait.

### E. Separate success from timely completion

For every contention class verify both the returned outcome and the elapsed
deadline. Bound pool checkout, connection creation, advisory locks, row locks,
statements, commit and cleanup with the same monotonic budget; map database
lock/statement timeouts to the public timeout error.

### F. Control test interleavings

Use explicit barriers, controlled clocks, SQL row/table locks and observable
database state rather than assuming one background worker is faster than
another. Rendering a frame must not implicitly advance simulated application
time while real network I/O is pending. For event subscriptions, open from an
explicit known cursor to test retained-history resets deterministically. When
a test fails, print the pending operation reason and database state.

### G. Bound durable identity storage with a documented retry horizon

Event retention must not silently bound publication deduplication. Store
identity mappings separately, keep pending publications protected regardless
of age, define and configure the retry horizon, prune expired identities
lazily in a transaction plus proactively on startup/maintenance for dormant
workspaces, and bound in-memory maps by both time and count.

### H. Cache validation digests with an old-node fallback

When a rolling schema adds a cached digest to avoid moving and parsing every
stored payload, new code may compare metadata plus digest, but rows written by
an older node carry NULL and must fall back to computing the digest in SQL.
Keep a same-key/same-metadata/different-content conflict test so digest checks
cannot silently accept a conflicting payload.

### I. Kill a blocked old-schema writer during replacement

A rolling rehearsal that replaces an idle old node misses in-flight mutations.
Hold a row lock from an independent connection, observe a real old-node write
blocked in `pg_stat_activity`, replace/kill that node, expire its stale lease,
and assert the distinctive uncommitted value is absent while confirmed state
survives. Rehearse schema-derived labels and old-image fail-closed guards
together with retained/late publication recovery.


### J. Ownership validity must survive the final blocking operation

Sampling authoritative time after a row lock is not enough if the ownership
INSERT or UPDATE can itself block (for example behind a table lock). Calculate
expiry inside the SQL write at execution time, return the resulting expires
value, and re-validate authoritative time after commit before reporting
success. Test delayed inserts, delayed updates, expired caller budgets and
immediate fenced use of the returned ownership. Distinguish acquisition
deadline, usable lifetime and durable mutation fencing.

### K. Test previous writers against new defaults and triggers

For every additive column, execute the previous writer's original INSERT and
UPDATE statement shape after the new migration and inspect the semantic value
written by the database default. Test repair migrations for zero/NULL legacy
rows. When an older writer can insert rows that a newer reader depends on,
capture identity in a database trigger instead of relying on the newer writer
discovering the row before eviction. Keep pending rows protected during
cleanup. Reference:
[references/migration-compatibility.md](references/migration-compatibility.md).

### L. Combine mixed-version operation with retention and interruption

Exercise old-writer publication, pending acknowledgement failure, newer
publication causing event eviction, retry through the current adapter and a
fresh adapter restart in one scenario. A separate unit check for each step is
insufficient when the guarantee lives in their interaction. Reference:
[references/migration-compatibility.md](references/migration-compatibility.md).

### M. Test both directions of discontinuity and state verification level honestly

Event cursors older than retained history and cursors ahead of the authoritative
sequence both require explicit reset/recovery. Never silently return current
with no events for an ahead cursor. Report whether a change is implemented,
integration verified, contention verified, operationally rehearsed or still a
residual limitation; name the exact schema version last exercised in container
rehearsals. Reference:
[references/snapshot-consistency.md](references/snapshot-consistency.md).

### N. A projection is only as trustworthy as its provenance

Never validate an older cached snapshot by reading authoritative revision
markers in a later transaction. Return snapshot and markers from one
repeatable-read transaction, or from the write transaction that committed
them, and cache only that coherent pair. Treat both standalone collaboration
writes and workspace-coupled writes as revision-advancing: a mutation that
leaves a logical version unchanged must still advance an authoritative
generation or the transactional expected-revision fence will accept stale
overwrites. Test concurrency by committing a peer mutation during snapshot
loading, then issuing an unrelated write from the stale node and inspecting
durable membership/content. Reference:
[references/snapshot-consistency.md](references/snapshot-consistency.md).

### O. Failed or uncertain persistence contaminates in-memory projections

Mutating live server state before persistence lets a rejected operation
survive in memory and become durable on the next unrelated successful write.
Build a cloned candidate, persist it, and install it only after authoritative
success. On any failed or uncertain write (including a lost commit
acknowledgment), invalidate the projection and require a fresh coherent
reload before serving; if recovery is unavailable, fail closed rather than
reuse cached/local state. Exercise the full sequence failure -> read ->
unrelated write -> restart across membership, sharing, account, comment,
workspace and CRDT paths. Reference:
[references/snapshot-consistency.md](references/snapshot-consistency.md).

### P. Deadline validation includes work after commit

The post-commit authoritative clock read is still part of the operation
budget: run it in a transaction with the remaining budget as lock/statement
timeout, recheck elapsed time after the read and commit, and clean up the
ownership row on timeout, error or expiry before returning. Apply the same
rule to worker claim/renew paths. Test the final validation delay
deterministically and assert both elapsed time and cleaned durable ownership.
Reference:
[references/lease-interleavings.md](references/lease-interleavings.md).

### Q. Compensation must identify the exact operation, not just the generation

A generation identifies an ownership period; multiple renewals can occur inside
it. Carry a monotonic per-generation operation identity (for example
`renewal_revision` incremented by each successful renewal) and match job,
owner, generation and revision in every cleanup/release predicate. Test
successive renewals where an older delayed timeout/release is inert and a newer
successful renewal survives. The schema column for a new identity must be
additive with a default so an older writer remains compatible during rolling
replacement.

### R. Bound compensation, classify uncertainty and rear deferred cleanup

A cleanup triggered after a primary failure or timeout must not consume the
primary error or hang the caller. Give cleanup its own short pool/lock/statement
budget, classify the outcome (`Cleared`, `AlreadySuperseded`, `AlreadyExpired`,
`Deferred`, `Uncertain`), expose counters and keep the original operation error.
If immediate cleanup cannot clear exact durable ownership, retain the exact
token/identity in a bounded deduplicated deferred queue, retry it explicitly and
at maintenance entry points, expose pending/recovered metrics, and treat the
ownership TTL as the final safeguard. Test a held row lock during workspace
acquisition followed by observable recovery and eventual cleared ownership.
Reference: [references/lease-interleavings.md](references/lease-interleavings.md).

### S. Maintenance sweeps need paged discovery and independent budgets

Do not materialize every workspace (`SELECT DISTINCT workspace_id`) before
applying a deletion budget. Discover only eligible workspaces through a
deterministic keyset page with a lookahead for `has_more`, return a resumable
cursor and track progress, and enforce independent limits on deleted rows,
scanned workspaces, committed batches and elapsed time. Stop cleanly on a
deadline timeout without losing independently committed batches; keep the
cursor before a workspace whose row budget was not exhausted so progress never
skips work. Exercise thousands of fresh or protected rows, a heavy backlog with
small workspaces, and startup maintenance under table contention.

## Workflow

- Write a regression that reproduces the interleaving or durable inconsistency
  against the real adapter (PostgreSQL/Redis) and checks final stored state.
- Combine adjacent guarantees in tests: publication identity + migration,
  consistent read + active writer, lease token + concurrent expected revision,
  database clock + blocking row lock, ownership write + post-commit lifetime,
  retention + delayed retry, old writer + trigger/default, blocked old-schema
  write + node replacement, cursor ahead + subscription reset, snapshot +
  marker provenance, failed candidate + unrelated write + restart, post-commit
  validation delay + deadline/cleanup.
- Add transaction-level validation/token tests and deterministic lock/barrier
  or SQL-lock orchestration tests for concurrency paths.
- Verify that rejected operations leave no workspace, collaboration, CRDT,
  outcome or publication changes.
- Keep ordinary cleanup bounded (`LIMIT` per publish) and maintenance cleanup
  batches in independent transactions with explicit row, workspace, batch and
  time budgets, resumable discovery cursor and pending protection. Give failure
  compensation its own bounded budget and deferred-recovery path.
- Split timing tests by property: late rejection, bounded completion and
  cleanup under contention each get their own assertion around the diagnostic
  delay plus cleanup budget. Retain complete failed-gate logs and check
  committed-range whitespace (`git diff --check <merge-base>`), not only the
  working tree.
- Keep large opt-in integration suites split by responsibility (support,
  coordination, persistence, migrations, retention, ownership) and measure
  shared-lock hold during coordination with an opt-in benchmark before treating
  request-path contention as a target.
- Run required external gates with their REQUIRE environment variables and
  record exact commands, versions and artifact paths.
- Keep the failure mode and residual limitation in the review ledger and study
  guide rather than claiming more than was exercised.

See [deep code review](../deep-code-review/SKILL.md) for the review-ledger rule
that coordinator assertions are insufficient without a durable-result check.
