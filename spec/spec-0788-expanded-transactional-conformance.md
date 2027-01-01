# Spec 0788: Expanded transactional adapter conformance

## Purpose and scope

Close the R30 transactional-adapter conformance gap. The shared contract in
`tests/common/transactional.rs` now exercises more than a single full snapshot:
it verifies collaboration state round trips, preserves earlier mutation
outcomes across later full writes without outcomes, commits scoped page
snapshots with their own durable outcome while keeping old outcomes and other
pages intact, and commits scoped block snapshots without invalidating durable
outcomes or collaboration state. SQLite runs this contract in the default core
suite and PostgreSQL runs the identical contract in its opt-in target.

## Evidence used

- R30 architecture/conformance finding: the shared transactional contract
  only covered one full snapshot and one outcome, leaving scoped page/block
  writes and collaboration round trips adapter-specific.
- `tests/common/transactional.rs`, `tests/sqlite_store.rs`,
  `tests/postgres_store.rs`, specs 0706 and 0769.

## Acceptance criteria

- **Given** any transactional snapshot adapter, **when** seeded, **then**
  workspace and collaboration version/sequence round trip.
- **Given** a full snapshot committed with an outcome and collaboration change,
  **then** both documents and the outcome are readable together.
- **Given** a later full snapshot without an outcome, **then** it persists the
  new workspace/collaboration state and preserves the earlier outcome.
- **Given** a scoped page snapshot with a new outcome, **then** the target page
  updates, unrelated pages stay unchanged, the new outcome is durable and the
  old outcome remains.
- **Given** a scoped block snapshot, **then** only that block updates while
  collaboration state and both outcomes remain durable.
- **Given** SQLite default tests or configured PostgreSQL tests, **then** both
  execute the same shared function without duplicated assertions.

## Test scenarios

- `tests/sqlite_store.rs::sqlite_obeys_transactional_snapshot_outcome_contract`
  (default core gate, expanded contract).
- `tests/postgres_store.rs::postgres_obeys_transactional_snapshot_outcome_contract_when_configured`
  (opt-in PostgreSQL, same expanded contract).
- Existing cluster/content snapshot tests.

## Plan and task list

1. Expand `assert_snapshot_outcome_contract` with collaboration round trips,
   preserved outcomes and scoped page/block writes.
2. Run the SQLite default contract test and compile the PostgreSQL target.
3. Update docs/changelog/spec index and commit.

## Verification

- Green: SQLite contract test passes with all expanded assertions;
  `cargo check --no-default-features --features postgres --test postgres_store`
  succeeds. Full PostgreSQL execution remains opt-in with its test URL.
