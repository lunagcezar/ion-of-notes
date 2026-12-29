# Spec 596 — End-to-end encrypted workspace vault

> Status note: Legacy opaque-vault format retired by spec 0654 (2026-12-29); kept as history only.

## Scope and evidence

The audit identified E2EE as a differentiator (server must not need to read
content). This spec adds an explicitly scoped end-to-end encrypted vault:
clients derive keys from a passphrase and encrypt snapshots before an opaque
server endpoint stores ciphertext. It is intentionally not presented as
transparent encryption of the existing collaborative CRDT/search pipeline.

## Acceptance and tests

- Given a workspace and passphrase, when encrypted, then a versioned envelope
  contains Argon2id parameters/salt, random nonce and AES-256-GCM ciphertext;
  serialized output contains no plaintext title, page id or passphrase.
- Given the same plaintext twice, then fresh random salt/nonce produce distinct
  envelopes; decrypting with the right passphrase/AAD returns the exact
  workspace.
- Given a wrong passphrase, modified ciphertext/tag, different associated data
  (workspace id or page id) or invalid envelope version/KDF/nonce/lengths,
  then decryption fails with a typed error or structure validation rejects it;
  out-of-range KDF memory/iterations/parallelism are rejected before use.
- Given a page, then page encryption binds both workspace and page ids.
- Given the server vault API, then `PUT /api/v2/e2ee/vault` stores metadata
  (`updated_at`, `updated_by`) and the opaque envelope, `GET` returns it
  without any key/plaintext, `DELETE` removes it, missing vault is `404`, and
  malformed envelopes are `400`; the normal workspace response does not contain
  hidden plaintext from the vault.
- Given documentation, then the boundary is explicit: opaque vault snapshots
  are server-blind, while collaborative plaintext CRDT/search/export features
  do not operate on encrypted content.

## Plan

Add `aes-gcm`/`getrandom`/`argon2` to `ion-model` and implement `crypto.rs`
with bounded KDF parameters, AEAD envelopes and workspace/page helpers; add
`EncryptedVault` to `CollabState` and the authenticated vault routes to the
policy/handler; extend SDKs and documentation; cover round-trip, tamper,
AAD binding, limits and server API behavior in `tests/crypto.rs`.
