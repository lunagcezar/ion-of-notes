# Spec 414 — Deployment validation tied to actual adapter selection

## Purpose and evidence

Resolve R7-06. Deployment validation accepts `postgres` from env even when the
binary lacks the feature or the selected runtime path uses JSON; ambient URL
presence overrides the declared mode.

## Acceptance criteria

- Runtime adapter selection derives from validated `DeploymentConfig` plus compiled feature support; mismatches fail closed with actionable errors.
- `local-desktop` rejects PostgreSQL/Redis overrides; `single-node-self-hosted` requires the selected compiled database adapter and explicit choice; `multi-node-self-hosted` requires shared `ClusterWiring` and compiled PostgreSQL/shared adapters before serving.
- Tests cover compiled-out PostgreSQL feature with URL set, conflicting `--database`/backend env, local-desktop with URL, and valid single-node paths; existing default serve behavior without mode env remains backward compatible.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — configuration/selection validation cases including feature flags.
- `tests/cli.rs` / `tests/deployment.rs` — startup rejection tests.

## Design

Introduce a pure `resolve_runtime_backend(config, features, args, env)` decision function returning the chosen adapter or error; `app::serve` uses it exclusively, and tests simulate feature flags rather than relying on target cfg where practical.

## Plan

- [x] Add resolved runtime backend decision and errors.
- [x] Wire serve to resolved adapter only.
- [x] Add mismatch/feature tests.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster runtime_backend_resolution_requires_matching_compiled_adapters`.
- `resolve_runtime_backend` derives the adapter from the mode, compiled feature
  flags, `--database` and URLs; `app::serve` uses only the resolved backend.
  Compiled-out PostgreSQL/Redis, conflicting arguments and local external
  overrides fail closed with actionable messages while legacy no-mode startup
  remains compatible.
