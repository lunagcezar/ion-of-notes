# Spec 487 - Serialize expected-revision checks within one PostgreSQL lease

## Purpose and scope

Correct R14-03: `persist_cluster_documents_fenced` validated expected workspace
and collaboration revisions with a plain `SELECT` before writing, then
validated only the lease token/expiry before commit. Two independent
operations sharing the same valid lease token and expected revision could both
observe the old revision, both write, and both commit; the second silently
overwrote the first instead of being rejected.

## Reproduced failure sequence

1. A node acquires one valid lease token with workspace revision 10 and
   collaboration revision 4.
2. Two callers build writes with the same `ClusterWriteContext` (same token
   and expected revisions) but different page titles/revisions or collaboration
   states.
3. A controlled database row lock holds validation/writes; both callers read
   expected revision 10 before either commits.
4. The lock releases; both transactions succeed and the final state contains
   only the last title with both mutations acknowledged.

## Acceptance criteria

- Expected-revision validation locks the authoritative workspace and
  collaboration rows in a fixed order (`workspace_meta` then `collab`) before
  comparing revisions, so concurrent fenced writers using the same lease
  serialize on those rows.
- The second conflicting workspace write or collaboration-only write returns
  `PermissionDenied` (`stale cluster write context`) and commits no workspace,
  collaboration, publication, CRDT, or mutation outcome change.
- Exactly one conflicting operation succeeds; its durable title/state is
  retained.
- Sequential operations under the same lease continue to succeed when each
  caller updates its expected revisions from the previous accepted result.
- Existing expired-token fencing and distinct-lease behavior remain covered.

## Design and implementation

In `src/store/postgres.rs::validate_cluster_write_start`, the revision reads
now use `SELECT ... FOR UPDATE` on `workspace_meta` (id 1) followed by `collab`
(id 1), both before checking expected revisions. Both rows stay locked through
the unit of work until transaction commit/rollback. This makes the optimistic
expected-revision check indivisible from the transaction's writes without
introducing a new version table: a waiting writer re-evaluates the row lock
under READ COMMITTED after the winner commits and observes the updated JSON
version, so its predicate fails and the transaction rolls back.

Fixed lock order avoids introducing a workspace/collaboration row-lock cycle.
The final lease-token/expiry check (`FOR UPDATE` on the lease row) still
happens after document persistence, preserving fencing against lease takeover
and expiry.

Alternatives considered:
- *Conditional revision `UPDATE ... WHERE` row-count checks*: viable but
  would duplicate revision storage beyond the existing JSON documents and
  require updating every write path.
- *Server-side mutex around requests*: insufficient at the persistence
  contract boundary and would not protect future asynchronous callers.

## Tests (red before implementation, green after)

`tests/multi_node_postgres.rs::postgres_same_lease_conflicting_writes_are_serialized`:

1. Holds `workspace_meta` row lock externally, starts two fenced workspace
   writes with the same lease token and expected revisions, waits until both
   block, releases the lock, and asserts exactly one succeeds while the other
   returns `PermissionDenied`.
2. Verifies final workspace revision 11/title of winner, only winner's pending
   publication exists, and only winner's `ClusterMutationOutcome` exists.
3. Performs a sequential write with updated expected revision 11/4 and asserts
   success.
4. Repeats the blocked-row-lock interleaving for two collaboration-only writes
   (`workspace = None`) at collaboration revision 4/5; asserts one accepted,
   one rejected, final collaboration state matches the winner, and the loser
   left no publication or mutation outcome.

Before this change the `SELECT` checks did not lock rows, so both transactions
could read revision 10 and both accept.

## Verification

- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres postgres_same_lease_conflicting_writes_are_serialized -- --test-threads=1`
  passed against PostgreSQL 16.

## Remaining limitations

- Ordinary server requests remain serialized by mutable `WorkspaceServer`
  ownership in this binary; this fix guarantees the stronger persistence
  contract for concurrent/future callers.
- The fence validates workspace/collaboration document revisions; CRDT-only
  fenced writes still validate lease token/expiry and rely on the lease holder
  serializing CRDT documents.
