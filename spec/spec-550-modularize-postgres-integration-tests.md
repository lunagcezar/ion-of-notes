# Spec 550 - Modularize the PostgreSQL integration test suite

## Purpose and scope

Address the maintainability follow-up from the seventeenth deep code review.
The opt-in PostgreSQL integration suite had grown to a single 6,345-line file
mixing shared fixtures with unrelated coordination, persistence, migration,
retention and ownership scenarios. Split it into focused modules without
changing test coverage or the `multi_node_postgres` test target name.

## Acceptance criteria

- `tests/multi_node_postgres/main.rs` remains the Cargo integration-test target
  and loads the repository's shared `tests/common/mod.rs` via an explicit
  `#[path]`, so the test target name and `--test multi_node_postgres`
  invocation are unchanged.
- Shared helpers live in `tests/multi_node_postgres/support.rs` (database
  truncation/reset, request builders, event/response/CRDT utilities and node
  builders) and are imported with explicit per-module imports.
- Scenarios are grouped by responsibility:
  - `coordination.rs` - shared adapters, multi-node servers, leases, events,
    subscriptions and acquisition deadlines.
  - `persistence.rs` - snapshots, projections, fenced writes, incremental and
    structural persistence, bulk staging, initialization and serialization.
  - `migrations.rs` - schema upgrades, legacy publication identities and
    mixed-version rehearsal.
  - `retention.rs` - bounded publication cleanup, retention, maintenance
    budgets, pagination and fairness.
  - `ownership.rs` - worker/workspace cleanup contracts, renewal identities,
    delayed post-commit validation and contention matrices.
- All 47 PostgreSQL scenarios remain discovered by the test target.
- The legacy release assertion in the shared-adapter scenario now releases the
  renewed operation identity and separately proves a superseded renewal/release
  is inert, matching the spec 539 operation-identity contract.
- Current documentation references the new directory layout.

## Design

Each module imports only the helpers and traits it uses; `support.rs` exposes
crate-visible helpers. No production code changes are required.

## Verification

`cargo test --no-default-features --features postgres --test multi_node_postgres -- --list`
reports 47 tests, and representative scenarios from each module pass against
the required PostgreSQL test database. `cargo check --tests` is warning-free.
