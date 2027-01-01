# Spec 0770: Split persistence coordinator outcome and snapshot helpers

## Purpose and scope

Begin the internal modularization of the persistence coordinator without
prematurely extracting `ion-storage`. Convert the single persistence file into
a module directory: `mod.rs` keeps admission, worker queue, revisions and
coordinator methods; `outcomes.rs` owns pending durable mutation outcomes; and
`snapshots.rs` owns transactional snapshot/outcome persistence helpers. Public
and crate-internal contracts remain unchanged.

## Evidence used

- R29 architecture recommendation to split persistence by responsibility after
  stabilizing atomicity.
- `src/server/persistence.rs` size and mixed responsibilities.

## Acceptance criteria

- **Given** the persistence module layout, **then** pending outcomes and
  snapshot persistence helpers live in separate focused files while existing
  callers compile unchanged.
- **Given** persistence, recovery, snapshot and idempotency suites, **then**
  behavior is unchanged.
- **Given** documentation inventory tests, **then** `AGENTS.md` reflects the
  new module tree.

## Test scenarios

- `cargo test --all-targets --no-default-features`
- `cargo test --test docs` / `bash scripts/bash/check-docs.sh`

## Plan and task list

1. Move persistence root to `src/server/persistence/mod.rs`.
2. Extract pending outcomes into `outcomes.rs` and snapshot helpers into
   `snapshots.rs` with minimal visibility.
3. Update `AGENTS.md` module tree and run gates.

## Verification

- Green: compilation and core persistence suites pass; docs tree test passes.
