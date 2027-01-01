# Spec 0797: Complete full persistence for multi-page structural mutations

## Purpose and scope

Close R31-03. Page creation/deletion/duplication, moves, subtree trash/restore
and reordering now take the explicit `write_structural` path, which persists a
complete workspace snapshot (queued asynchronously when a background writer is
enabled) instead of a single-page scope with synthetic ids such as
`__page_order__`. Clustered adapters still derive their exact page-diff scope
from the copy-on-write baseline, preserving scoped PostgreSQL writes.

## Evidence used

- R31-03: valid reorder vanished and digest diverged after reopen; subtree
  trash left descendants active; subtree restore left descendants trashed; a
  parent marker removed by child trash reappeared after reopen.
- `src/server/usecases/pages.rs`, `src/server.rs::commit_write`,
  `src/server/persistence/admission.rs::schedule_full_persist`.

## Acceptance criteria

- **Given** a valid page reorder, **then** the complete order and coherent
  revision digest survive SQLite reopen.
- **Given** trashing or restoring a page subtree, **then** every descendant
  receives the matching trashed state and parent `ChildPage` marker changes
  survive SQLite reopen, with coherent digest.
- **Given** a structural mutation on an async desktop server, **then** the
  complete snapshot is queued without blocking the UI thread.
- **Given** clustered PostgreSQL storage, **then** structural writes continue
  to resolve to the minimal changed-page diff scope rather than rewriting
  unrelated pages.
- **Given** failure recovery, **then** a failed full snapshot blocks later
  dependent full writes until baseline recovery (spec 0795).

## Test scenarios

- `tests/failure_matrix.rs`:
  `structural_page_mutations_survive_sqlite_reopen` (order, subtree trash,
  subtree restore and parent marker removal across SQLite reopen and digest
  recomputation).
- Existing incremental page command, PostgreSQL structural scope and SQLite
  persistence tests.

## Plan and task list

1. Add red four-scenario reopen regression; observe reorder rollback.
2. Add `write_structural` and non-blocking full-snapshot scheduling; route
   create/delete/duplicate/move/trash/restore/reorder through it.
3. Run failure-matrix/persistence tests and commit docs.

## Verification

- Red observed: reorder returned 200 but SQLite reopened with the original
  page order.
- Green: all four structural scenarios persist exactly across SQLite reopen
  with matching revision/digest.
