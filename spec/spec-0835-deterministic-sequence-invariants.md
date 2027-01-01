# Spec 0835: Deterministic command sequences and shared invariants

## Purpose and scope

Close R32 test-strategy recommendation. Add deterministic command-sequence
property coverage that after every operation verifies structural integrity,
digest coherence, edit-revision monotonicity, exact incremental-confirmation
equivalence to full snapshot, SQLite durability and backup/restore
recoverability; check both memory and SQLite adapters, plus an opt-in
PostgreSQL sequence in the external adapter suite.

## Evidence used

- R32 proposed sequence (create/child/trash/restore/move/duplicate/reorder/
  replace/restart/backup/restore) and property table.
- Existing property tests (0808), structural conformance (0806), and restore
  verification (0814/0823/0824).

## Acceptance criteria

- **Given** a deterministic seeded sequence of create/edit/trash/restore/move/
  duplicate/reorder/replace operations, **then** every step preserves
  hierarchy/digest/revision invariants and incremental confirmation equals full
  workspace.
- **Given** identical sequences in memory and SQLite, **then** page contents
  match and SQLite reopen plus backup/restore reproduce the final workspace.
- **Given** opt-in PostgreSQL configuration, **then** the structural sequence
  passes invariants, confirmation equivalence and reopen durability.

## Test scenarios

- `tests/workspace_sequences.rs::deterministic_command_sequences_preserve_invariants_in_memory_and_sqlite`
- `tests/workspace_sequences.rs::structural_subtree_sequence_restores_coherently_before_restart_backup_and_restore`
- `tests/postgres_store.rs::postgres_command_sequence_preserves_invariants_when_configured`

## Plan and task list

1. Add deterministic sequence harness with invariant checks after every step.
2. Run memory+SQLite dual sequence, structural subtree backup/restore sequence
   and opt-in PostgreSQL sequence.
3. Verify and commit.

## Verification

- `workspace_sequences` 2 passed: 36-step deterministic sequence in memory and
  SQLite matched content, invariants, confirmation equality, reopen and
  backup/restore; subtree trash/restore/move/duplicate sequence restored.
- Opt-in PostgreSQL sequence passed against disposable PostgreSQL with truncate,
  six operations, confirmation equality and reopen equality.
