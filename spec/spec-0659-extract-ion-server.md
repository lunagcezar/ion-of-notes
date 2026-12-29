# Spec 0659 — Extract the `ion-server` application contract crate

## Purpose and evidence

R19-10 left `ion-server` as a later extraction after contracts stabilize.
The declarative v2 route policy table, capability facade and OpenAPI generator
are pure application contracts that depend only on `Method`/`Capability`/
version constants from `ion-contract`; they do not need server state, stores
or HTTP adapters.

## Scope

Extract route policy, capabilities and OpenAPI generation into the
`ion-server` workspace crate. Keep the root server routes as facades so
existing `server::routes` / `server::*` paths stay unchanged. Full state,
use cases, persistence adapters and HTTP adapters remain in the root crate
until `ion-storage`/collab boundaries stabilize.

## Acceptance criteria

- Given `ion-server`, then it depends only on `ion-contract` and serde_json
  with no UI, network/runtime, database or tracing dependency.
- Given the root server, then route policy/capabilities/OpenAPI exports and
  conformance tests behave identically through facade files.
- An architecture test enforces the crate dependency boundary.
- The split is limited to contracts; no server state is duplicated.

## Test scenarios

New architecture test `server_contracts_are_in_the_ion_server_crate`;
existing route, contract, OpenAPI and docs tests.

## Verification

`cargo test --offline --test architecture --test routes --test contract --test docs`
passed; `cargo check --offline --all-targets` passed.
