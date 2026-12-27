# Spec 516 - Shared PostgreSQL ownership-window validity contract

## Purpose and scope

Address the shared-semantics opportunity in the fifteenth review: workspace
leases and worker leases independently implemented expiry comparisons. R15-01
and R15-02 showed both could return unusable ownership after delayed writes.
Extract the common validity window while keeping workspace (token/revision)
and worker (generation/claim) contracts separate.

## Acceptance criteria

- `src/cluster/postgres/ownership.rs` defines `LeaseWindow`
  (`expires_at_ms`, `is_active_at`, `remaining_ms`) and
  `validate_returned_ownership(expires_at_ms, now_ms)`.
- Workspace lease acquisition/commit validation uses `LeaseWindow` for active
  and returned-lifetime checks (including delayed ownership writes).
- Worker claim/renewal active-window checks and post-commit validation use the
  same helpers.
- Delayed workspace and worker ownership regressions (specs 505/506) remain
  green.
- Module is listed under `src/cluster/postgres/` in the AGENTS source map and
  the docs module map.

## Implementation

- Adds `src/cluster/postgres/ownership.rs` and `mod ownership` in
  `src/cluster/postgres/mod.rs`.
- `leases.rs` and `workers.rs` call `LeaseWindow`/`validate_returned_ownership`
  for active comparisons and post-commit checks.

## Verification

- `cargo check --locked --all-targets --no-default-features --features postgres`
  passed.
- `postgres_workspace_lease_survives_delayed_ownership_writes_and_deadline`
  and `postgres_worker_claim_and_renew_survive_or_reject_delayed_ownership_writes`
  passed.

## Residual limitations

- Workspace leases still have a caller deadline parameter while worker
  claim/renew do not; adding a bounded worker acquisition deadline is separate
  API work.
- Ownership identity contracts (token vs generation) intentionally remain
  distinct.
