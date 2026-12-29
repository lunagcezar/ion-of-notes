# Spec 408 — Multi-node operational documentation and recovery

## Purpose and evidence

Complete ADR-023 with an operator-facing guide covering supported modes,
configuration, coordination guarantees, failure handling, backup/restore with
shared content and honest readiness limits. The sixth review emphasized that a
successful build or in-process test is not operational verification.

## Acceptance criteria

- `docs/operations/multi-node.md` documents the three modes, required backends, node ID,
  environment variables, fail-closed behavior and `ClusterWiring` ports.
- It defines session/authorization/realtime consistency, worker fencing and the
  browser-ticket limitation.
- It specifies a shared-content backup/restore procedure (quiesce, consistent
  database+content snapshot, fresh restore, byte/verification checks, restart
  and second backup) and states that PostgreSQL/shared-content operation
  rehearsal remains pending.
- It contains a failure-handling table and a readiness matrix separating
  implemented/integration-verified from runtime/operationally verified.
- `docs/operations/deployment.md`, `docs/index.md`, `docs/architecture.md` and the review
  ledger link the guide; automated docs checks guard required recovery content.

## Test scenarios (written before implementation)

- `tests/docs.rs` — `multi_node_operations_guide_covers_prerequisites_and_recovery`.
- Existing cluster/docs test suites remain green.

## Design

Keep the operational procedure in one guide owned alongside deployment docs.
The guard test checks that prerequisites, lease/event/worker/content terms,
backup order, failure table and pending readiness labels remain present and
that the guide is not marked operationally verified while external rehearsal
is absent.

## Plan / tasks

- [x] Write the multi-node operations and recovery guide.
- [x] Link it from deployment, index, architecture and review ledger.
- [x] Add the docs guard test and run all relevant suites.
- [x] Commit the final spec.

## Verification

- Green, `cargo test --locked --no-default-features --test docs --test cluster`.
- Limitation: external PostgreSQL/Redis multi-container execution, multi-node
  backup/restore rehearsal and rolling-upgrade testing remain **Runtime
  verified / Operationally verified pending**, exactly as recorded in
  `docs/operations/multi-node.md`.
