# Spec 0657 — Extract the `ion-client` typed core crate

## Purpose and evidence

R19-10 proposed `ion-client` as the typed client and transport abstraction.
The client core, request-based resource modules and retry policy were mixed in
the root crate with domain-specific extensions that still depend on root
collaboration/webhook/media orchestration.

## Scope

Create the `ion-client` workspace crate for the generic `Client<A>` transport
core, retry policy and request-based calls for blocks, pages, databases,
templates, views and E2EE administration. Move `PageVersion`/`PageSnapshot` and
`Access`, MLS sharing protocol contracts into `ion-model`/`ion-e2ee` and URL
encoding into `ion-contract` so the client crate has no dependency on the root
crate. The root `src/client` facade wraps `ion_client::Client` via `Deref` and
keeps account, collaboration, comments, media, sharing-legacy extension and
webhook methods.

## Acceptance criteria

- Given `ion-client`, then its manifest depends only on `ion-contract`,
  `ion-model`, `ion-e2ee`, serde and serde_json, with no UI/server/storage/
  network runtime dependency.
- Given `ion-client` sources, then they never reference root `crate::server`,
  `crate::client`, `crate::model`, `crate::e2ee`, store or UI layers.
- Given the root public API, then `Client<A>` preserves constructors, Deref
  access to moved request methods and all extension methods.
- Shall move shared contract types (`url_encode`, `Access`, `PageSnapshot`,
  `PageVersion`, MLS protocol structs) to their owning crates with facade
  re-exports.

## Test scenarios

New architecture test `typed_core_client_is_a_separate_ion_client_crate`;
existing client, remote, E2EE, contract and docs suites.

## Verification

`cargo check --offline --all-targets` passed; architecture, client, contract,
E2EE and docs suites passed.
