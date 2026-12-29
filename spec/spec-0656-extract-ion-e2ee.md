# Spec 0656 — Extract the `ion-e2ee` cryptographic domain crate

## Purpose and evidence

R19 found OpenMLS, HPKE, AES-GCM and Argon2 inside `ion-model`, mixing pure
workspace data with the cryptographic protocol implementation. ADR-030 calls
for an independent E2EE domain crate with a small public surface.

## Scope

Move `e2ee.rs` (with `checkpoint`/`managed`), encrypted envelopes and content
helpers from `ion-model` into the `ion-e2ee` workspace crate depending on
`ion-model`. The root `model` facade re-exports both crates so existing
`ion_of_notes::model::*` imports stay stable. Cryptographic dependencies move
with the crate.

## Acceptance criteria

- Given `ion-e2ee`, then its manifest depends on `ion-model` and crypto crates
  only, with no UI, server, client, store, HTTP, database or tracing dependency.
- Given `ion-model`, then it no longer declares OpenMLS, HPKE, AES-GCM or
  Argon2 and contains only domain data/rules.
- Given the root crate, then `src/model.rs` re-exports both `ion-model` and
  `ion-e2ee`, preserving all existing public model paths.
- An architecture test guards dependency direction and crate boundaries.

## Test scenarios

New architecture test `crypto_domain_is_compiler_enforced_ion_e2ee_crate`;
existing crypto, E2EE identity/sharing/security/workspace tests and docs gate.

## Verification

`cargo check --offline --all-targets` passed; architecture, docs and E2EE test
suites passed after extraction.
