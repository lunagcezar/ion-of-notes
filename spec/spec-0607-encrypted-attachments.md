# Spec 607 — Encrypted attachments and chunked media

> Status note: Legacy encrypted attachment API/persistence retired by spec 0654 (2026-12-29); kept as history only.

## Scope and evidence

In E2EE workspace mode the server cannot validate, thumbnail or transcode
plaintext media. This spec adds a client-encrypted attachment package with a
versioned manifest and independently authenticated chunks, plus opaque server
storage and chunk retrieval for E2EE workspaces.

## Acceptance and tests

- Given an attachment key derived from the page key with HKDF-SHA256, then
  `encrypt_attachment` produces a versioned chunked AES-256-GCM package whose
  encrypted metadata contains filename/content type and whose chunk nonces bind
  the random prefix + chunk index and AAD binds chunk order/count.
- Given multi-chunk, single-chunk and empty files, then decrypting restores
  exact bytes/metadata; wrong key, wrong attachment AAD, tampered metadata,
  tampered/reordered/truncated chunks, invalid chunk count/size and invalid
  base64/structure fail with typed errors.
- Given serialized encrypted attachment JSON, then filename, content type and
  plaintext bytes are absent.
- Given a local ciphertext cache, then encrypted attachments persist as private
  JSON under `attachments/` and reject cross-workspace/page access.
- Given E2EE mode, then `/api/v2/e2ee/attachments` list/get/put/delete stores
  only opaque packages with revision checks (`409` stale expected revision) and
  `/api/v2/e2ee/attachments/{id}/chunks/{index}` returns one encrypted chunk or
  `404` out of range; plaintext mode routes remain rejected; invalid packages
  are `400`; responses/logs contain no plaintext metadata.
- Given docs/spec catalog, then API contract, data model, security guide,
  requirements and changelog are updated.

## Test scenarios

`tests/e2ee_attachments.rs`: chunk round-trips (multi/single/empty), tamper/
reorder/truncate/wrong-key/wrong-AAD, local cache permissions/plaintext scan,
server attachment CRUD/revision/chunk endpoint/mode gating.

## Plan

Add chunk encryption helpers/DTOs in `ion-model::e2ee`, local attachment cache
methods in `src/e2ee.rs`, attachment routes/policies/handlers and tests, then
document and commit.
