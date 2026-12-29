# Spec 0655 — Extract the shared `ion-contract` crate

## Purpose and evidence

R19 found the typed client importing request/response/error/envelope types
from `crate::server`, coupling transport contracts to the server facade.
ADR-030 proposes extracting shared contracts first.

## Scope

Create the `ion-contract` workspace crate containing `Method`, `ApiRequest`,
`ApiResponse`, `Envelope<T>`, `RequestTransport`, `ApiError`, `ListResponse`,
capability/connection metadata, API version constants, request IDs and bearer
parsing. Re-export it from `server` to preserve existing public paths while the
client imports contract types from `ion_contract`.

## Acceptance criteria

- Given the workspace, then `ion-contract` is a member with only serde/serde_json/uuid
  dependencies and no model, UI, server, network or database dependency.
- Given the client, then request/response/error types are imported from
  `ion_contract` rather than `crate::server`.
- Given existing `ion_of_notes::server::*` and top-level re-exports, then all
  public paths continue to compile.
- A dependency architecture test fails if contract types return to the root
  crate or the contract crate gains infrastructure dependencies.

## Test scenarios

New architecture test `shared_contract_is_a_separate_workspace_crate`;
existing contract, client, web and docs tests.

## Verification

`cargo check --offline --all-targets` passed after extraction; architecture
and contract/documentation test suites passed.
