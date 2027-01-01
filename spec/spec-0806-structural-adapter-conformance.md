# Spec 0806: Structural mutation conformance across SQLite and PostgreSQL

## Purpose and scope

Extend the shared adapter conformance suite with a server-level structural
mutation contract. The same function seeds a workspace with nested child pages
and parent/nested `ChildPage` markers, runs V2 reorder, subtree trash and
subtree restore, then reopens the adapter after each operation and verifies
exact order, subtree flags, marker recomposition and recomputed digest
coherence. SQLite runs it by default; PostgreSQL runs the identical contract in
its opt-in test target.

## Evidence used

- R31-03: four SQLite structural failures were reproduced, while PostgreSQL
  behavior had not been checked through the same public suite.
- `tests/common/transactional.rs`, `tests/sqlite_store.rs`,
  `tests/postgres_store.rs`.

## Acceptance criteria

- **Given** a nested page tree persisted through an adapter, **then** a valid
  V2 reorder survives reopen with exact order and coherent digest.
- **Given** subtree trash, **then** all descendants are trashed and parent
  markers removed after reopen with coherent digest.
- **Given** subtree restore, **then** descendants are active and parent/nested
  markers are recreated once after reopen with coherent digest.
- **Given** both SQLite default and configured PostgreSQL targets, **then**
  both execute the same shared public contract without duplicate assertions.

## Test scenarios

- `tests/sqlite_store.rs::sqlite_obeys_structural_mutation_contract`
- `tests/postgres_store.rs::postgres_obeys_structural_mutation_contract_when_configured`
  (external execution recorded in spec 0815)
- Existing expanded snapshot outcome and server structural regressions.

## Plan and task list

1. Add shared `assert_structural_mutation_contract` using real reopen closures.
2. Wire SQLite default test and PostgreSQL opt-in test.
3. Run SQLite test, compile PostgreSQL target, commit docs.

## Verification

- Green: SQLite structural contract passes; PostgreSQL target compiles with
  the same contract (runtime execution in spec 0815).
