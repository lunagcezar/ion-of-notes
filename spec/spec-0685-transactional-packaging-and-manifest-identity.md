# Spec 0685: Transactional packaging, skip-build reuse and manifest identity

## Purpose and scope

Close R20-06 and R20-07. Android `--skip-build` deleted the output directory
before checking whether an APK existed, and packaging rebuilt the directory and
archive non-transactionally while the manifest lacked source/toolchain/feature
identity. A tested APK could therefore differ from the distributed package and
manifest.

## Evidence used

- R20-06: Android manifest/archive contained APK `dbb0b3d6…` while the
  distribution directory and physical TalkBack evidence used `efd39a4c…`.
- R20-07: isolated `package-android.sh --skip-build` fixture deleted its APK
  before failing with a missing-APK error.

## Acceptance criteria

- **Given** `package-android.sh --skip-build` (or PowerShell `-SkipBuild`) with
  an existing APK, **then** the APK is reused from the output directory and
  never removed before the new package is verified.
- **Given** any packaging failure (build, missing input, manifest or archive
  verification), **then** the previous output directory and archive remain
  intact.
- **Given** a successful package, **then** `manifest.json`, `SHA256SUMS`, the
  package directory and the compressed archive contain identical artifact
  hashes, and `scripts/package_manifest.py verify` succeeds.
- **Given** a manifest, **then** it records platform, target, profile, version,
  source commit, dirty state, toolchain, features, server mode, optional tested
  artifact SHA-256 and per-file size/SHA-256.

## Test scenarios

- `tests/deployment.rs`:
  - `android_package_skip_build_preserves_existing_apk_on_failure`
  - `package_manifest_verifies_directory_and_archive_identity`
  - `packaging_scripts_stage_transactionally_and_verify_manifests`

## Verification

- `cargo test --no-default-features --test deployment`
- Bash scripts syntax-checked with `bash -n`; `scripts/package_manifest.py`
  compiled with `python3 -m py_compile`.
- Android distribution directory regenerated from the tested APK and verified
  against its archive/checksums.
