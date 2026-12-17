# Spec 293 — Shared collaboration storage contract

## Purpose

Apply the fifth review's immutable revision policy through the collaboration
store port. Exercise the same behavior against JSON, SQLite and PostgreSQL.

## Acceptance criteria

- Given a snapshot stored through the port, when it is loaded or retried after
  reopening, then the complete state is preserved.
- Given an existing revision key or a duplicate key in an incoming snapshot,
  when the revision content conflicts or the incoming key is ambiguous, then
  the whole write is rejected.
- Given an incoming snapshot that omits a previously retained revision, when
  the save succeeds, then the omitted revision is pruned.

## Tests and plan

1. Exercise the shared contract through the JSON, SQLite and PostgreSQL ports.
   The PostgreSQL test requires a disposable configured database.
2. Validate immutable keys before JSON replacement and inside the PostgreSQL
   write transaction. Keep SQLite comparisons in its normalized storage path.
3. Run default and PostgreSQL feature tests.

The tests exercise real store adapters, including reopen. No binary startup or
visual change is introduced. JSON serializes in-process writers and is
intended for a locally owned profile. SQL protects writes between connections.

The JSON contract test reproduced the conflicting write before implementation.
Afterward the JSON and SQLite contracts and the default suite passed. The
PostgreSQL test builds with its feature enabled. To exercise it against a
disposable database, set `ION_OF_NOTES_POSTGRES_TEST_URL` and run
`cargo test --no-default-features --features postgres --test postgres_store`.
