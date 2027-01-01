# Spec 0834: Bind validation evidence to published artifact hashes

## Purpose and scope

Close R32-08. Add `scripts/evidence_bundle.py` to bind physical and
operational summaries (device/runtime/logs/check results) to exact package
artifact hashes under `evidence/<commit>/<artifact-sha256>/`. Extend
`package_manifest.py verify --evidence` to explicitly report which packaged
components have matching physical/operational validation bytes and fail on
mismatches.

## Evidence used

- R32 artifact comparison: rehearsal Android server hash `694a0982…` differed
  from published server `563fa41c…`, so evidence did not certify the packaged
  executable.
- Existing package manifest/publisher verification from specs 0685/0705/0817.

## Acceptance criteria

- **Given** matching package manifest, physical summary and operational
  summary, **then** `bind` writes manifest/runtime/summary/logs/checksums under
  `evidence/<commit>/<tested-apk-sha>` and reports matching components.
- **Given** a validation summary whose APK/server hash differs from the
  package artifact, **then** binding fails with an explicit mismatch.
- **Given** package verification with `--evidence`, **then** it reports
  `validated component` lines and the packaged component list; tampered
  evidence files fail checksum verification.

## Test scenarios

- `tests/release.rs::evidence_bundle_binds_validated_components_to_package_bytes`

## Plan and task list

1. Implement evidence bind/verify layout, checksum ledger and component matching
   for APK and server artifacts.
2. Wire package manifest verifier optional evidence report.
3. Add synthetic package/evidence regression including mismatch failure and
   record final artifact binding during consolidation.

## Verification

- Release regression passed: bind produced evidence bundle for commit/APK key,
  package verify with `--evidence` reported `android-client-apk` matching
  physical bytes and `android-server-node` matching operational bytes, and
  mismatched APK evidence was rejected.
