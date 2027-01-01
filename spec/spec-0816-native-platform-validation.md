# Spec 0816: Native Android validation for the R31 artifact; Windows remains external

## Purpose and scope

Validate the R31 desktop artifact natively on the physical Android tablet via
ADB: build a fresh arm64-v8a debug APK/server package from the current source,
install cleanly, launch the NativeActivity, verify process liveness/logcat
cleanliness and capture the first frame. Android server-node failover over
Redis/PostgreSQL on the same tablet was verified in spec 0815. Native Windows
installation cannot be executed in this Linux environment and remains an
explicit external check.

## Evidence used

- Physical `SM-X230` tablet serial `RXGL80HHHSP` (Android 17 / API 37).
- `scripts/bash/package-android.sh` and `scripts/bash/smoke-android-physical.sh`.
- R31 review residual list: Android physical and Windows native validation.

## Acceptance criteria

- **Given** the R31 source tree, **then** a fresh Android package builds,
  verifies manifest/archive integrity and publishes atomically.
- **Given** the physical tablet, **then** clean install, activity launch,
  process-alive check, clean logcat and non-empty first-frame screenshot pass.
- **Given** evidence, **then** device model/API/serial and APK SHA-256 are
  recorded under `target/android/physical/r31/summary.json`.
- **Given** no Windows host/native runtime, **then** Windows native install is
  reported as unrun rather than claimed.

## Test scenarios

- `bash scripts/bash/package-android.sh --profile debug --abi arm64-v8a --output-dir dist/android-arm64-v8a`
- `bash scripts/bash/smoke-android-physical.sh --serial RXGL80HHHSP --apk dist/android-arm64-v8a/ion-of-notes.apk --output target/android/physical/r31 --skip-build`
- Existing deployment/package manifest drift tests in the default gate.

## Plan and task list

1. Build fresh R31 Android client/server package.
2. Run physical smoke on the connected SM-X230 and inspect summary.
3. Record Android evidence and explicit Windows-unrun gap; commit docs.

## Verification

- Green package: 5 artifacts verified, archive verified, package published.
- Green physical smoke: `status=physical-smoke-captured`, model `SM-X230`,
  API 37, APK SHA-256
  `568e62fc817a09bb0ad35939ff1af750f3bdfc232f6aaa9286ce344ff8009565`,
  clean install/first-frame/process-alive/logcat checks all true; screenshot
  at `target/android/physical/r31/first-frame.png`.
- Windows native install remains unrun (no Windows runtime here); Android
  server-node Redis/PostgreSQL failover evidence is in spec 0815.
