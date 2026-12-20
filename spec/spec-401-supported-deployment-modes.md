# Spec 401 — Supported deployment modes and prerequisites

## Purpose and evidence

Implement ADR-023's explicit operational modes. The sixth review recommended
rejecting deployment configurations that cannot satisfy the guarantees of the
selected mode instead of silently running process-local coordination.

## Acceptance criteria

- Three modes are explicit: `local-desktop`, `single-node-self-hosted` and
  `multi-node-self-hosted`.
- Local desktop requires local files/media, in-process realtime/workers and
  non-PostgreSQL persistence.
- Single-node self-hosted requires SQLite or PostgreSQL and rejects JSON files
  and a startup without `--database`/`ION_OF_NOTES_POSTGRES_URL`.
- Multi-node self-hosted requires PostgreSQL, shared object content storage,
  shared realtime distribution, shared worker ownership and a non-empty node
  ID. Incomplete combinations return all applicable prerequisites.
- `ION_OF_NOTES_DEPLOYMENT_MODE` parsing defaults unchanged when absent and
  rejects unknown values; `--serve` fails closed for unsupported runtime wiring
  rather than pretending multi-node guarantees without cluster adapters.
- The cluster module provides the ports/wiring used by specs 402-407.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — `deployment_modes_and_prerequisites_are_validated`.
- Existing CLI/server suites remain green without deployment-mode variables.

## Design

Add `src/cluster/` with `DeploymentConfig`, `DeploymentMode`, backend enums,
`validate_deployment`, `validate_runtime_prerequisites` and
`deployment_from_env`. `app::serve` validates environment configuration and
fails with `InvalidInput` for unknown or unsupported combinations. The
`ClusterWiring` value attaches revision, content, event and worker ports to a
`WorkspaceServer` without changing default single-node behavior.

## Plan / tasks

- [x] Add deployment config parsing and static/runtime validation.
- [x] Wire startup validation and add regression tests.
- [x] Document modes and commit the foundation for the following cluster specs.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster` — 7 passed
  covering deployment modes plus the attached cluster foundation.
- Multi-node CLI startup intentionally fails closed
  (`MultiNodeWiringUnavailable`) until explicit shared `ClusterWiring` is
  provided by an embedding or a future production adapter configuration.
