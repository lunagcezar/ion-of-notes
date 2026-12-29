# Spec 296 — SQLite history deltas

## Purpose

The spec-295 benchmark shows that repeated one-page saves read and compare an
increasing amount of unchanged SQLite history. Use the last acknowledged
history on the same connection to derive appended and pruned revisions in
memory. Keep the full reconciliation path for a cold or externally modified
database.

## Acceptance criteria

- Given a recent successful write on the same SQLite connection, when the next
  snapshot is saved, then only the appended and pruned historical rows require
  work in SQLite. Unchanged revisions retain their rows.
- Given a commit from another connection, when this adapter next saves, then
  it reconciles with the actual durable rows and rejects conflicts.
- Given a failed transaction, when the adapter retries or reopens, then the
  last successful history remains the source of truth.

## Tests and plan

1. Use the spec-295 pre-change measurements as the performance baseline.
2. Test a second connection that prunes and reuses a revision key while the
   first connection still holds its preceding acknowledged state.
3. Reuse the immutable-revision comparison to derive the delta, guard the
   baseline in the SQLite write transaction, and install it only on commit.
4. Verify the history contracts, the desktop suite and the benchmark again.

The real database file integration covers independent store handles and
reopen. No binary startup or desktop layout changes.

The connection guard uses SQLite's
[`PRAGMA data_version`](https://www.sqlite.org/pragma.html#pragma_data_version)
inside an [immediate write transaction](https://www.sqlite.org/lang_transaction.html).

The before-and-after benchmark and its variability are recorded in
[`docs/engineering/performance-roadmap.md`](../docs/engineering/performance-roadmap.md). The regression
reuses a revision key after pruning it on a second connection and verifies
that the first connection rejects the stale snapshot.
