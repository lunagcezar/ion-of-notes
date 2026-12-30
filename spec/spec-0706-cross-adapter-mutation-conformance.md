# Spec 0706: Cross-adapter mutation conformance suite

## Purpose and scope

Provide one shared idempotency/mutation contract exercised against in-memory,
SQLite and PostgreSQL adapters so replay, duplicate suppression, restart
replay and payload-mismatch conflict semantics cannot drift between storage
implementations.

## Evidence used

- R21-01/R21-04 fixes and their memory/SQLite tests.
- Roadmap 0706 after the Phase 1 integrity fixes.

## Acceptance criteria

- **Given** the shared contract helper, **when** run against the in-memory
  server, **then** same-key replay is idempotent, duplicate pages are absent
  and same-key/different-payload returns 409.
- **Given** a SQLite-backed server across reopen, **then** the same contract
  plus restart replay passes without duplicating the page.
- **Given** a configured PostgreSQL test database, **then** the same contract
  plus restart replay is exercised by the opt-in PostgreSQL test.

## Test scenarios

- `tests/mutation_conformance.rs`:
  `memory_and_sqlite_share_the_idempotency_contract`
- `tests/postgres_store.rs`:
  `postgres_mutation_conformance_when_configured`

## Plan and task list

1. Add shared idempotency contract helpers in `tests/common/idempotency.rs`.
2. Add the memory/SQLite conformance test and the opt-in PostgreSQL conformance
   test.
3. Verify default and feature-gated compilation, update docs and commit.
