# Spec 292 — Transactional SQLite history reads

## Purpose

The fifth review found that SQLite reads collaboration metadata and version
rows with separate snapshots. Read both from one SQLite read transaction,
including reads through independently opened store handles.

## Acceptance criteria

- Given concurrent commits of complete states, when a reader loads collaboration
  state, then its metadata and history belong to a single committed state.
- Given a legacy inline history document or a new document with empty history,
  when it is loaded, then the original format or empty state is preserved.

## Tests and plan

1. Start bounded concurrent writes and reads through separate connections to a
   real SQLite database. Compare each result with the complete expected states.
2. Read both tables in one transaction and keep the existing JSON error and
   legacy fallback behavior.
3. Run the focused SQLite integration suite and default tests.

The reopened file integration tests cover the storage seam. There is no new
binary entry point to smoke-test, and this spec has no visual surface.

Before the fix, the concurrent read test returned a mixed state. After the fix,
the same test and the SQLite integration suite passed.
