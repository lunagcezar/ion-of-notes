# Spec 609 — Encrypted CRDT sync log and rollback/equivocation detection

> Status note: Legacy encrypted CRDT sync log API/persistence retired by spec 0654 (2026-12-29); pure crypto helpers remain library primitives only.

## Scope and evidence

E2EE page content updates need an ordered relay the server cannot read, plus
client verification against omission/rollback/equivocation. This spec adds an
append-only encrypted update log with signed hash chaining and checkpoints,
local trusted heads, and a client-side rollback/equivocation checker.

## Acceptance and tests

- Given a page group application message (MLS ciphertext payload) or opaque
  encrypted bytes, then `create_sync_update` builds a canonical signed entry
  with `seq`, `key_epoch`, `author_device_id`, `payload`, `previous_hash`,
  `entry_hash` and Ed25519 `signature`; signatures/hashes cover workspace/page/
  sequence/epoch/author/payload/previous hash.
- Given a chain, then `verify_sync_chain` accepts contiguous entries starting at
  expected cursor/previous hash, verifies each author signature/hash, returns
  the head, and rejects tampering, wrong key/author, gaps, wrong sequence,
  wrong previous hash or wrong page/workspace.
- Given a trusted local head, then `check_sync_head` rejects rollback (lower
  seq) and same-seq different-hash equivocation; `detect_equivocation` rejects
  peer heads that disagree at the same seq; the local ciphertext store persists
  trusted heads privately.
- Given E2EE sync routes, then `GET /api/v2/e2ee/pages/{id}/sync?since=` returns
  entries since a cursor and head; `POST` verifies active author device/signature/
  hash/chain/sequence, appends atomically with `409` on sequence conflicts and
  rejects invalid/tampered entries; reads/writes follow page shares.
- Given an MLS-encrypted CRDT payload, then a peer verifies the hash chain and
  decrypts the payload with its MLS group key while the server sees only
  ciphertext/chain metadata.
- Given docs/API/data-model/security/requirements/changelog, then they describe
  the sync log and client verification boundary.

## Test scenarios

`tests/e2ee_sync.rs`: MLS payload + chain roundtrip, tamper/gap/rollback/
equivocation checks, local trusted head persistence, server append/fetch cursor/
conflict/invalid-entry/revoked device and share ACL.

## Plan

Add sync DTOs/hash-chain helpers/local trusted head in `ion-model`/`src/e2ee`,
server `e2ee_sync` log + routes/handlers/policies, and tests/docs.
