# Spec 0692: Extend ion-server contracts and guard coordinator boundaries

## Purpose and scope

Address R20-13 without starting a speculative new crate. Move the retryable
mutation identity/outcome contract into `ion-server`, preserve historical root
paths through a facade, re-evaluate `ion-storage`, and lock coordinator versus
presentation boundaries with architecture tests.

## Evidence used

- R20-13: `ion-server` owned only route policy/capabilities/OpenAPI while
  mutation identity lived in root `cluster/mutations.rs`; account/workspace/
  transition coordinators were already egui-free while E2EE rendering lives in
  `e2ee/editor/view.rs`.

## Acceptance criteria

- **Given** `ion-server`, **then** it owns `ClusterMutationIdentity`,
  `ClusterMutationOutcome` and the deterministic fingerprint helper; root
  `src/cluster/mutations.rs` re-exports them without changing public paths.
- **Given** async operation coordinators, **then** architecture tests reject
  `egui`/`eframe` dependencies in account/workspace/transition coordinators
  and reject rendering in the E2EE editor coordinator.
- **Given** ADR-031, **then** `ion-storage` remains deferred with the next
  boundary prerequisite documented after R20 stabilization.

## Test scenarios

- `tests/architecture.rs`:
  - `server_contracts_are_in_the_ion_server_crate` (mutation contract)
  - `operation_coordinators_stay_separated_from_presentation`

## Verification

- `cargo test --no-default-features --test architecture --test docs`
