# Spec 0769: Shared transactional snapshot/outcome conformance suite

## Purpose and scope

Add one shared integration contract exercised by every transactional snapshot
adapter: persist workspace, collaboration and a durable mutation outcome
together; verify both are readable; then persist a later snapshot without an
outcome and verify the earlier durable operation remains intact.

## Evidence used

- R29 roadmap: transactional consistency should be tested through a shared
  adapter conformance suite rather than adapter-specific assertions only.

## Acceptance criteria

- **Given** any `SnapshotStore + WorkspaceStore + CollabStore` adapter, **then**
  `assert_snapshot_outcome_contract` passes with exact workspace and outcome
  roundtrip.
- **Given** the SQLite adapter, **then** the shared contract runs in the default
  core suite.
- **Given** optional PostgreSQL configuration, **then** the same contract runs
  against Postgres without duplicating assertions.

## Test scenarios

- `tests/sqlite_store.rs`:
  `sqlite_obeys_transactional_snapshot_outcome_contract`
- `tests/postgres_store.rs`:
  `postgres_obeys_transactional_snapshot_outcome_contract_when_configured`
- Existing shared history/idempotency contracts.

## Plan and task list

1. Add `tests/common/transactional.rs` shared contract.
2. Wire SQLite default and PostgreSQL opt-in tests.
3. Run SQLite test and compile PostgreSQL target.

## Verification

- Green: SQLite contract test passes; PostgreSQL feature test target compiles.
