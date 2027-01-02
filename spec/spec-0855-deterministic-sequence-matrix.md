# Spec 0855: Deterministic property and sequence matrix across adapters

## Purpose and scope

Expand the deterministic property/sequence strategy from R32 into a shared
matrix across in-process memory, SQLite, HTTP (`RemoteRest` over Axum) and
opt-in PostgreSQL adapters. The shared runner in `tests/common/sequence.rs`
executes the same seeded 36-step create/edit/trash/restore/move/duplicate/
reorder/replace sequence and checks after every step: mutation response equals
subsequent GET, workspace integrity, digest coherence, edit-revision
monotonicity and incremental-confirmation reconstruction. SQLite/HTTP reopen
verify durability; PostgreSQL runs the identical sequence and compares its
content signature with memory.

## Evidence used

- R33 roadmap recommendation to extend deterministic property and sequence
  coverage beyond memory/SQLite and beyond a short hard-coded PostgreSQL list.
- Existing sequence harness (spec 0835), mutation-response conformance (spec
  0844) and structural adapter conformance (spec 0806).

## Acceptance criteria

- **Given** the same seeded 36-step sequence, **then** memory, SQLite, HTTP and
  PostgreSQL adapters preserve all invariants at every step and produce the
  same normalized content signature.
- **Given** create/update/move/duplicate/replace responses, **then** each
  returned DTO equals a subsequent GET on every transport.
- **Given** SQLite/HTTP or PostgreSQL storage, **then** reopening the store
  reproduces the final workspace; SQLite backup/restore remains covered.
- **Given** PostgreSQL is not configured, **then** the opt-in test explicitly
  skips unless `ION_OF_NOTES_REQUIRE_POSTGRES_TESTS=1`.

## Test scenarios

- `tests/workspace_sequences.rs::deterministic_command_sequences_preserve_invariants_in_memory_and_sqlite`
- `tests/workspace_sequences.rs::deterministic_sequence_matrix_matches_memory_sqlite_and_http_transport`
- `tests/postgres_store.rs::postgres_command_sequence_preserves_invariants_when_configured`
- `tests/workspace_sequences.rs::page_mutation_responses_match_get_replay_restart_and_backup`

## Plan and task list

1. Extract the shared deterministic sequence runner and normalized content
   signature into `tests/common/sequence.rs`.
2. Add compressed HTTP transport sequence and SQLite reopen assertion.
3. Expand the opt-in PostgreSQL test to the identical 36-step sequence and
   compare against memory.
4. Verify memory/SQLite/HTTP locally and PostgreSQL against a disposable
   container, update docs and commit.

## Verification

- `workspace_sequences` passed all 4 tests: memory/SQLite/HTTP deterministic
  matrix (36 steps, response-GET equality, confirmation reconstruction, SQLite
  reopen/backup and HTTP SQLite reopen).
- PostgreSQL opt-in test passed against PostgreSQL 16 (`postgres_command_sequence_preserves_invariants_when_configured`, 36 steps and reopen).
