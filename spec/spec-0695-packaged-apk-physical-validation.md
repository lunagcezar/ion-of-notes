# Spec 0695: Validate the physical tablet with the APK extracted from the package

## Purpose and scope

Close the R20-06 follow-up and roadmap 0695: rebuild the Android package from
the stabilized source, verify manifest/checksum/archive/directory identity, and
repeat the TalkBack physical validation using the APK extracted from the
published archive rather than a separately built APK.

## Evidence used

- R20-06 divergence: manifest/archive APK `dbb0b3d6…` differed from the tested
  APK `efd39a4c…`.
- Spec 0685 transactional packaging and manifest verifier; specs 0680/0688
  TalkBack bridge and encrypted-editor accessibility projection.

## Acceptance criteria

- **Given** source commit `20e06fb` (clean tree), **when**
  `bash scripts/bash/package-android.sh --profile debug --abi arm64-v8a` runs,
  **then** `manifest.json`, `SHA256SUMS`, package directory and `.tar.gz`
  archive agree and `scripts/package_manifest.py verify` passes.
- **Given** the published archive, **when** extracted to a clean directory,
  **then** the extracted APK hash equals the manifest/directory APK hash
  (`d2f08275ad269e136a12b058363b3fde32048162ed163fcd6b511da326db144f`).
- **Given** the physical SM-X230 tablet, **when** the extracted APK is
  installed and TalkBack is enabled, **then** the semantic tree and activation
  actions pass (Settings/General/close, Projects page switch, Share open/close,
  to-do toggle, block focus with soft keyboard).

## Test scenarios

- Packaging verification:
  `python3 scripts/package_manifest.py verify --out dist/android-arm64-v8a --archive dist/ion-of-notes-0.1.0-android-arm64-v8a-debug.tar.gz`
  and extracted-directory verify.
- Physical evidence under `target/android/physical/`:
  `package-verification.txt`, `package-apk.sha256`,
  `package-talkback-tree.xml`, `package-talkback-status.txt`,
  `package-talkback-actions.log`, `package-talkback-instrumentation.txt`,
  `package-talkback-focus.txt`, `package-talkback.png`.

## Verification

- Package build and verifier passed; archive and extracted APK hashes matched.
- Physical SM-X230 instrumentation log `PASS`; keyboard `mInputShown=true`.

## Follow-up (spec 0696)

After the final gate exposed the REST snapshot CRDT ordering defect, spec 0696
rebuilt the package from clean source commit
`3640ac292ae7eeb6ca6ff80712cc4c0c2b8e4d5c` and repeated the SM-X230 TalkBack
validation on the extracted APK
(`0336fb2a398c7f58be529b25279be6ec8dbff11dac392a8f5ace90f15f2428d9`). The
original `20e06fb`/`d2f08275…` values above record the initial spec 0695
verification; current package hashes are in `docs/operations/packaging.md`.
