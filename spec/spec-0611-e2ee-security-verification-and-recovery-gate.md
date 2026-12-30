# Spec 611 — E2EE security verification, recovery drills and release gate
> Historical note (spec 0691): spec 0670 later recorded the project production decision with the README disclaimer; this checklist remains verification guidance and the independent audit is still outstanding verification, not a deployment gate under that decision.

## Scope and evidence

Transparent E2EE must not be declared production-ready from happy-path tests
alone. This spec adds end-to-end verification of encrypted backup/restore,
key recovery, decrypt-after-restore and absence of plaintext leaks, plus the
documented release gate and residual risks.

## Acceptance and tests

- Given an E2EE workspace with workspace key, page ciphertext, attachment
  package, signed sync chain and recovery-key-wrapped workspace key, when a
  complete SQLite/uploads backup bundle is created, then no bundle file
  (database, manifest, uploads) contains the secret page title, attachment
  filename, workspace key or recovery key as bytes/text.
- Given that bundle restored into a fresh directory, then the restored
  workspace/collab state still holds the encrypted records; decrypting the
  recovery envelope recovers the workspace key; deriving page/attachment keys
  decrypts the original title/attachment bytes; verifying the restored sync
  chain yields the same head; everything works without server plaintext.
- Given repeated tampering/wrong-key/wrong-AAD/rollback attempts across
  page/attachment/MLS/sync envelopes, then they continue to fail closed.
- Given docs, then `docs/security/e2ee.md` has a release-gate section covering pinned
  OpenMLS/HPKE primitives, no custom crypto, key recovery/backup drills,
  ciphertext-only logs/temp/local cache, rollback/equivocation verification,
  dependency review, residual risks and the requirement for independent
  cryptographic review before production; the local gate clearly does not claim
  production readiness yet.
- Given requirements/changelog/spec catalog, then they record the gate.

## Test scenarios

`tests/e2ee_security.rs`: full E2EE backup/restore/recovery/decrypt/sync-chain
roundtrip with bundle binary plaintext scan; tamper/wrong-key matrix; docs gate
and index marker checks.

## Plan

Add the end-to-end security/recovery integration tests, append the release
gate/checklist and residual-risk status to `docs/security/e2ee.md`, update security
assurance docs/requirements/spec catalog/changelog and verify no plaintext
leaks.
