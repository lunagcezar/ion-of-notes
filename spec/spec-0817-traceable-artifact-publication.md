# Spec 0817: Traceable publication of the current validated artifacts

## Purpose and scope

Bind the physically validated R31 Android artifact to a verified package
manifest and archive with an explicit clean source commit and tested-artifact
hash. Republish the Android arm64-v8a debug package transactionally with
`tested_artifact_sha256` equal to the APK hash installed and smoke-tested on
the physical SM-X230 tablet, preserving previous generations and verifying the
package/archive before publication.

## Evidence used

- R31 roadmap: traceable publication of current artifacts.
- Spec 0816 physical smoke evidence and package manifest/publisher scripts.

## Acceptance criteria

- **Given** the validated APK, **then** republished manifest records
  `source_commit`, `source_dirty = false`, `tested_artifact_path` and matching
  `tested_artifact_sha256`.
- **Given** package publication, **then** `package_manifest.py verify` passes
  for both package directory and archive and previous generations remain
  preserved atomically.
- **Given** documented traceability, **then** packaging docs record commit,
  APK/server/archive SHA-256 hashes and sizes without claiming unbuilt
  platforms.

## Test scenarios

- `bash scripts/bash/package-android.sh --profile debug --abi arm64-v8a --output-dir dist/android-arm64-v8a --skip-build --tested-sha256 <validated-apk-sha>`
- Existing packaging/manifest/drift tests in the default gate.

## Plan and task list

1. Republish package with tested hash and inspect manifest/archive verification.
2. Record exact commit/artifact hashes in packaging docs and spec.
3. Commit traceability docs.

## Verification

- Manifest source commit `f4ad4d3ecf65977e186815cf4c58df7d7bc6c66c`,
  `source_dirty=false`, tested artifact `ion-of-notes.apk` SHA-256
  `568e62fc817a09bb0ad35939ff1af750f3bdfc232f6aaa9286ce344ff8009565`.
- Package verified (4 artifacts) and archive verified; server binary SHA-256
  `694a0982f69303967ac66bcc92bd7081b55fcd1b5d90a9e0c3ac21c1a43c5e5d`.
