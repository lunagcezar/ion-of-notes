# Spec 605 — E2EE device identity, HPKE envelopes and recovery

## Scope and evidence

ADR-029 selects OpenMLS (RFC 9420) + HPKE (RFC 9180). Before encrypted
workspaces can exist, clients need verifiable device identities, approved
multi-device enrollment, HPKE key envelopes, opaque recovery-key records and
local private-key storage through the existing OS credential-store port.

## Acceptance and tests

- Given a device identity, then it uses an Ed25519 OpenMLS basic credential key
  and an X25519 HPKE keypair; signing/verifying binds the workspace, member,
  device id, signing key and HPKE key; tampering or another key fails.
- Given HPKE sealing to a device's public key, then the recipient private key
  opens it only with matching AAD; wrong device, wrong AAD or tampered
  ciphertext fails; envelope JSON contains no plaintext.
- Given a recovery key (32 random bytes, base64) and payload, then
  `encrypt_recovery_bundle` wraps it with the Argon2id + AES-256-GCM envelope
  bound to workspace/member; wrong key/member fails and no plaintext/key is in
  the serialized envelope.
- Given a device enrollment request, then the server verifies its self
  signature and requires approval by an active device of the same member once
  a member has an active device; duplicate device ids are conflicts, invalid
  signatures/approver/body are validation errors; only public fields are stored
  and returned.
- Given another active device of the same member, then a signed revocation marks
  the target device revoked with signer/signature metadata; unsigned/forged or
  self-revocation is rejected.
- Given `/api/v2/e2ee/recovery`, then PUT validates only envelope structure and
  stores `{envelope, updated_at, updated_by}`, GET returns it or 404, DELETE
  removes it; plaintext never reaches the server.
- Given local key storage, then `store/load/delete_device_identity` use
  `CredentialStore` (native keychain or private fallback) and never workspace
  files; stored payload includes private key material in the secret store.
- Given docs, API contract/security/data-model/spec index are updated.

## Test scenarios

`tests/e2ee_identity.rs`: identity sign/verify/approval, HPKE roundtrip/tamper/
AAD/wrong recipient, recovery bundle/key/AAD, credential-store store/load/delete,
server enrollment/approval/conflict/revocation and recovery endpoint CRUD.

## Plan

Add OpenMLS/HPKE dependencies to `ion-model`, implement `model/e2ee.rs` and the
root credential-store helper `src/e2ee.rs`, add device/recovery fields to
collab state and policy/handler routes, document API/security/model, and run
the new integration tests.
