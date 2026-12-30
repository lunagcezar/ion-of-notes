# Spec 0705: Tested artifact identity verification

## Purpose and scope

Close R21-07: the manifest accepted any `tested_artifact_sha256` string and
verification never checked it against the distributed artifact. Record the
explicit artifact path (with platform defaults for existing scripts), require a
well-formed 64-character hex digest, and fail verification when the declared
hash does not match the packaged artifact.

## Evidence used

- R21-07 reproduction: a package with a fictitious file and a 64-zero tested
  hash verified successfully.
- Specs 0685/0695 manifest identity and physical package evidence.

## Acceptance criteria

- **Given** a manifest with a filled tested hash, **when** the hash is not a
  64-character hex digest, **then** manifest writing/verification fails.
- **Given** a manifest with a filled tested hash and no explicit path, **then**
  the platform default client artifact path is recorded in
  `tested_artifact_path`.
- **Given** a declared tested hash that differs from the packaged artifact,
  **then** `package_manifest.py verify` fails with `tested artifact hash
  mismatch`.
- **Given** a matching tested hash and packaged artifact, **then**
  verification succeeds and existing current packages with null tested hashes
  remain valid.

## Test scenarios

- `tests/deployment.rs`:
  `package_manifest_verifies_directory_and_archive_identity`
- Packaging script drift checks for manifest fields.

## Plan and task list

1. Extend manifest write/verify with `tested_artifact_path`, format validation,
   default artifact resolution and checksum comparison.
2. Update deployment tests to compute a real hash, assert the recorded path,
   test mismatch failure and keep tamper detection.
3. Document the fields and run deployment/docs tests.

## Verification

- `package_manifest_verifies_directory_and_archive_identity` passed: matching
  hash recorded with `ion-of-notes.apk`, zero-hash mismatch failed with the
  expected message, and tampered artifact verification still fails.
