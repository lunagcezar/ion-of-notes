# Spec 0654 — Remove retired legacy E2EE flows and formats

## Purpose and evidence

ADR-030 (spec 0651) retired the legacy opaque workspace vault, legacy
workspace-derived encrypted attachment API and legacy encrypted sync-log
format because no unpublished installations need compatibility.

## Scope

Remove the server routes, handlers, policy entries, client calls, collaboration
persistence fields and legacy vault model types for `/api/v2/e2ee/vault`,
`/api/v2/e2ee/attachments` and `/api/v2/e2ee/pages/{id}/sync`. Keep generic
encrypted-envelope/key primitives where they support current recovery code and
keep pure cryptographic helpers tested independently.

## Acceptance criteria

- Given a v2 request to the retired vault, attachment or page sync routes, then
  no active route/policy/handler accepts it.
- Given serialized collaboration state, then attachment/sync/vault fields are
  no longer persisted.
- Given an encrypted page share flow, then legacy page PUT bypass protection
  for MLS pages remains in place without legacy-object checks.
- Given the generic `EncryptedEnvelope`, then its passphrase encryption and
  tamper checks still pass.

## Test scenarios

Updated `tests/crypto.rs`, `tests/e2ee_attachments.rs`, `tests/e2ee_sync.rs`,
`tests/e2ee_security.rs`, `tests/e2ee_sharing.rs`; removed only server flow
tests for retired routes while retaining pure crypto primitives.

## Plan

1. Remove vault route/model/collab fields and update `tests/crypto.rs`.
2. Remove attachment and sync routes/handlers/client calls/collab fields and
   legacy tests referencing them.
3. Remove legacy-object checks in MLS sharing and update API/data-model/security
   docs; mark historical specs retired.

## Verification

`cargo test --locked --test crypto --test e2ee_attachments --test e2ee_sync
--test e2ee_security --test e2ee_sharing --test contract --test docs` passed.
