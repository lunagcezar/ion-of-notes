# Spec 486 - Coherent startup snapshots during active PostgreSQL mutations

## Purpose and scope

Correct R14-02: clustered startup loaded existing workspace and collaboration
documents through `initialize_or_load_snapshot` under the default READ
COMMITTED isolation. Although the advisory initialization lock serialized
fresh initializers, ordinary writers did not take it, so a startup running
against an active database could combine metadata from one committed revision
with page/block or history rows from a later commit.

## Reproduced failure sequence

1. Workspace metadata is at revision 10 with page title `old`; a writer starts
   a transaction changing metadata/history to revision 11 and title `new`.
2. The initializer's first query reads revision 10 metadata, then blocks on
   the writer's page/table lock.
3. The writer commits; the initializer resumes under READ COMMITTED and reads
   the new page row, returning workspace metadata revision 10 with title
   `new`, a pair that never existed in one commit.

## Acceptance criteria

- Concurrent empty-database initializers still serialize on the advisory
  initialization lock and converge on one seeded workspace/collaboration
  identity.
- Existing documents are read only after the initialization transaction has
  committed/released, through one fresh `REPEATABLE READ` transaction that
  reads workspace metadata, pages, blocks, collaboration metadata and history
  versions together.
- Startup racing active page, collaboration or CRDT mutations returns a state
  equal to one committed database snapshot, never a mixed revision.
- Concurrent startup never invokes seed closures when both documents already
  exist.
- The combined workspace/collaboration pair returned on a racing startup
  remains coherent with respect to both documents.

## Design and implementation

`PostgresStore::initialize_or_load_snapshot` now has two explicit phases on
one checked-out connection:

1. A short READ COMMITTED transaction takes `pg_advisory_xact_lock`, checks
   row existence for `workspace_meta` and `collab`, seeds only missing
   documents from the caller closures, and commits. This transaction never
   loads an existing snapshot.
2. A fresh transaction at `REPEATABLE READ` is started *after* phase 1
   commits/prereleases the lock. It calls `read_workspace` and `read_collab`
   and commits, returning their pair.

This avoids the repeatable-read-with-waiting-lock trap: a snapshot taken
before waiting for the advisory lock could miss another initializer's commit.
Because the seed and read phases are separated, the read snapshot is always
established after any initialization transaction it waited for. Existing
writers remain serialized with each other by their own lease/fencing
transactions; startup simply obtains a coherent read snapshot.

Alternatives considered:
- *Keep one repeatable-read transaction and acquire the advisory lock first*:
  rejected because the lock statement establishes the snapshot before waiting,
  hiding another starter's seed commit.
- *Keep READ COMMITTED and combine separate loads*: rejected; the test above
  reproduces a torn pair.

## Tests (red before implementation, green after)

- `tests/multi_node_postgres.rs::postgres_initialization_during_active_mutations_returns_one_committed_snapshot`
  - Seeds workspace/collab at version 10/title `old`, locks `workspace_pages`
    in `ACCESS EXCLUSIVE` mode inside a writer transaction, updates metadata,
    page row and collaboration history (inserting version 999) to revision 11
    committed title `new`, starts an initializer thread, waits until its read
    blocks on the writer lock, commits the writer, and asserts the initializer
    returned one coherent old pair (revision 10, `old`, collab revision 10, no
    999). Then asserts a fresh startup returns the complete new pair (revision
    11, `new`, collab version 999).
  - The closures passed to startup return an error if invoked, proving
    existing documents are not reseeded.
- Existing `postgres_concurrent_initialization_converges_on_one_snapshot`
  remains green for concurrent empty-database startup.

## Verification

- `cargo test --locked --no-default-features --features postgres --test multi_node_postgres initialization -- --test-threads=1`
  against disposable PostgreSQL 16 passed (2 passed).

## Remaining limitations

- The startup seed phase still relies on an advisory lock key shared by
  PostgreSQL nodes; administrative SQL that bypasses the migration/seed
  contract is outside this guarantee.
- CRDT authoritative documents are loaded separately by clustered sync paths
  after startup; their transaction-level fencing and reload behavior is
  covered by spec 475/spec 486 follow-up tests rather than part of the startup
  document pair.
