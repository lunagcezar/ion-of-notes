# Client and server packaging (spec 0673)

Every platform aims to ship two main executables or packages: the native
**Ion of Notes Client** and the **Ion of Notes Server**. Packaging scripts live
under `scripts/bash/` and `scripts/powershell/` (spec 0672) and write to
`dist/<platform>/` plus a compressed archive, `manifest.json` and
`SHA256SUMS`.

## Linux (native or Docker server)

```bash
bash scripts/bash/package-linux.sh --profile release
pwsh -File scripts/powershell/package-linux.ps1 -Profile release
# Optional Docker server image exported as a tar instead of the native binary:
bash scripts/bash/package-linux.sh --profile release --docker-server
```

Outputs under `dist/linux-x86_64/`:

- `bin/ion-of-notes` — desktop client (eframe/egui).
- `bin/ion-of-notes-server` — headless server (`--no-default-features
  --features native-tray,postgres,redis`); omitted when `--docker-server` exports
  `ion-of-notes-server-docker.tar` and `ion-of-notes-server-docker.txt` instead.
- `share/ion-of-notes/vendor/dictionaries` — bundled spelling dictionaries
  expected relative to the executable.
- `share/licenses/ion-of-notes/` — license and third-party notices.
- `manifest.json` and `SHA256SUMS`; archive
  `dist/ion-of-notes-0.1.0-<host-triple>-<profile>.tar.gz`.

`--profile debug` reuses the fast developer build; release is the default.

## Android (APK client + headless server executable)

Prerequisites: Android SDK, side-by-side NDK (`ANDROID_NDK_HOME` or newest
under `<sdk>/ndk`), JDK `keytool`, and Rust targets `aarch64-linux-android` /
`x86_64-linux-android` (`rustup target add aarch64-linux-android
x86_64-linux-android`).

```bash
bash scripts/bash/package-android.sh --profile release --abi arm64-v8a
pwsh -File scripts/powershell/package-android.ps1 -Profile release -Abi arm64-v8a
```

Outputs under `dist/android-arm64-v8a/`:

- `ion-of-notes.apk` — signed NativeActivity client APK.
- `ion-of-notes-server` — Android aarch64 (or x86_64) headless server binary
  built with `postgres,redis` (override with
  `ION_OF_NOTES_ANDROID_SERVER_FEATURES`) for `adb push` to `/data/local/tmp`
  and running under `adb shell`, including multi-node mode.
- `licenses/`, `manifest.json`, `SHA256SUMS` and the `.tar.gz` archive.

On a device:

```sh
adb install -r dist/android-arm64-v8a/ion-of-notes.apk
adb push dist/android-arm64-v8a/ion-of-notes-server /data/local/tmp/
adb shell chmod 755 /data/local/tmp/ion-of-notes-server
adb shell 'ION_OF_NOTES_OWNER_PASSWORD=... ION_OF_NOTES_DATA_DIR=/data/local/tmp/ion-data /data/local/tmp/ion-of-notes-server --serve 127.0.0.1:8787 --database /data/local/tmp/ion-data/data.sqlite3'
adb forward tcp:8787 tcp:8787
```

## Windows (native build or cross/Docker)

On Windows the script builds the native MSVC target and creates zip archives:

```powershell
pwsh -File scripts/powershell/package-windows.ps1 -Profile release
```

From Linux/macOS, install a MinGW-w64 linker (`x86_64-w64-mingw32-gcc`) or use
the Docker toolchain:

```bash
bash scripts/bash/package-windows.sh --profile release --docker
pwsh -File scripts/powershell/package-windows.ps1 -Profile release -Docker
# Native cross-compile when a MinGW-w64 linker is on PATH:
bash scripts/bash/package-windows.sh --profile release
```

Outputs under `dist/windows-x86_64/`: `bin/ion-of-notes.exe` (client),
`bin/ion-of-notes-server.exe` (server), licenses, shared dictionaries,
`manifest.json` and `SHA256SUMS`; the zip archive is written next to the
package directory as
`dist/ion-of-notes-0.1.0-x86_64-pc-windows-gnu-<profile>.zip`. The Docker
builder is `packaging/windows/Dockerfile` (Rust 1.100.1 + MinGW-w64). Spec
0679 verified the debug Docker build on Linux: the container keeps the Rust
toolchain on `PATH`, root-owned container output is cleaned safely, and the
zip archive is copied into `dist/`.

## Verification rules

- Packaging is transactional (specs 0685 and 0704): every script stages the
  package in a sibling temporary directory, validates inputs, generates and
  verifies the manifest/checksums/archive, and publishes into an immutable
  generation directory through one atomic `current` pointer. The output
  directory and archive are stable paths through that pointer, so both switch
  together; a failed build or verification leaves the previous complete
  distribution intact. `--skip-build` / `-SkipBuild` reuses an existing Android
  APK from the output directory without deleting it first. The non-POSIX
  fallback stages a verified generation and journals public-path moves so the
  next publisher startup completes or rolls back an interrupted publication
  (spec 0729). Recovery reconciles each artifact independently, keeps an
  already verified pair and never deletes a public original without a backup;
  repeated recovery is idempotent (spec 0737). POSIX and fallback publication
  and recovery share one inter-process lock for the full transaction so a
  concurrent publisher waits or recovers an abandoned journal after an abrupt
  exit (spec 0745).
- Packages carry both the client and server artifacts in one directory and
  manifest; `scripts/package_manifest.py` writes `manifest.json` and
  `SHA256SUMS` and records platform, target triple, profile, version, source
  commit, source dirty state, Rust toolchain, enabled features, server mode,
  optional tested artifact SHA-256 and explicit `tested_artifact_path`,
  per-file kind, size and SHA-256. When a tested hash is present it must be a
  64-character hex digest and match the packaged artifact at that path;
  verification fails otherwise (spec 0705).
- Every package is verified with
  `python3 scripts/package_manifest.py verify --out <dir> --archive <archive>`
  before publication; this checks the directory against the manifest, the
  checksum list against the exact file set, and archive members against the
  directory. `--tested-sha256` / `-TestedSha256` (or
  `ION_OF_NOTES_TESTED_SHA256`) records the exact APK or binary used for
  physical validation.
- Check every archive manually with `sha256sum -c SHA256SUMS` in the package
  directory (PowerShell: compare `Get-FileHash` values from the manifest).
- Server packages must pass `ion-of-notes-server --preflight` with the target
  deployment variables, and release builds are smoke tested from the packaged
  binaries with the existing header/auth and SQLite restart checks.
- Android server builds are validated on the physical tablet per
  [Android physical validation](android-physical-validation.md); Windows
  cross-builds require the MinGW or Docker toolchain above because the
  default host has no Windows SDK.

## Verified Android package (spec 0695)

Spec 0696 refreshed this package from the clean final source.

The final debug package rebuilt from clean source commit
`3640ac292ae7eeb6ca6ff80712cc4c0c2b8e4d5c` (spec 0696) passed
`scripts/package_manifest.py verify` for both the directory and archive:

- `dist/ion-of-notes-0.1.0-android-arm64-v8a-debug.tar.gz` SHA-256
  `bab85295b5b02ba9c63843c8a0821136477ce0ebf0d6a5d88e7fc6caf2f02525`
- `ion-of-notes.apk` SHA-256
  `0336fb2a398c7f58be529b25279be6ec8dbff11dac392a8f5ace90f15f2428d9`
  (manifest, directory, archive member and extracted APK all matched)

The archive was extracted to a clean directory, verified again, and the
extracted APK was installed on the physical SM-X230 for TalkBack validation
(see `target/android/physical/package-verification.txt` and the
[Android physical validation protocol](android-physical-validation.md#spec-0695-packaged-apk-validation)).
The earlier spec 0695 verification of clean commit `20e06fb` (APK
`d2f08275ad269e136a12b058363b3fde32048162ed163fcd6b511da326db144f`) is
preserved in spec 0695; spec 0696 rebuilt and revalidated the final source.


## R31 traceable publication (spec 0817)

The physical-smoke Android debug arm64-v8a package was republished through the
transactional package publisher with `tested_artifact_sha256` bound to the
APK that was installed on `SM-X230` (`RXGL80HHHSP`). Manifest source commit:
`f4ad4d3ecf65977e186815cf4c58df7d7bc6c66c` (`source_dirty: false`); package artifacts:
APK `568e62fc817a09bb0ad35939ff1af750f3bdfc232f6aaa9286ce344ff8009565`
(313,192,929 bytes), server
`694a0982f69303967ac66bcc92bd7081b55fcd1b5d90a9e0c3ac21c1a43c5e5d`
(178,480,080 bytes); archive
`dist/ion-of-notes-0.1.0-android-arm64-v8a-debug.tar.gz` SHA-256
`38d3acaaa781cd04c9801634c9477adbe8bf93260c55fd926e3cba09c84f0836`. The package manifest and archive were verified by
`package_manifest.py verify`; the previous generation is preserved as the
atomic legacy copy under `dist/.ion-releases/`.


## Final R31 artifact refresh (spec 0818)

After the final-gate fixes in spec 0818 (synchronous full-replacement
persistence reporting and desktop snapshot edit-revision propagation), the
Android arm64-v8a debug package is rebuilt from the clean spec 0818 commit and
physically smoke-tested again on `SM-X230` (`RXGL80HHHSP`). The authoritative
source commit, tested APK hash and artifact hashes are recorded in
`dist/android-arm64-v8a/manifest.json`; the physical evidence is in
`target/android/physical/r31-final/summary.json`. This supersedes the earlier
spec 0817 package built from `f4ad4d3e` without rewriting its historical
record.


## Evidence-bound validation (spec 0834)

Physical and operational runs are bound to exact package artifact bytes with
`scripts/evidence_bundle.py bind --package <package> --physical <summary>
--operational <summary> --out evidence`. The bundle is stored at
`evidence/<source_commit>/<tested_artifact_sha256>/<run-id>/` with manifest, runtime,
summary, sanitized logs and `checksums.txt`; each bind stages a complete run and
publishes it atomically while preserving previous runs. Verify the package and report
which components were validated with
`python3 scripts/package_manifest.py verify --out <package> --archive <archive>
--evidence <bundle>`; mismatched APK/server hashes fail binding and
verification.


## R32 final artifact and evidence binding (spec 0838)

The final R32 Android debug arm64-v8a package was built from clean code commit
`f5265665304fa1d23295380dc3d735e8a3ce1f33` and bound to physical and operational
evidence:

- package manifest SHA-256: `8074f1e0a9e27acf65bdfe40efc1168fb734ed81b780bf7f222b4cabd784cb9f`
- APK SHA-256: `117f7f761850f9b4632ef9c2f8c027c123364405514061e784115ee6dcae4486` (313,795,041 bytes)
- server SHA-256: `9a208b3aa141d28df336592609be0a79f0e0e156e0c255a5af6d035545fc1ba1` (178,787,696 bytes)
- archive `dist/ion-of-notes-0.1.0-android-arm64-v8a-debug.tar.gz` SHA-256:
  `22ac7304dd799b132d98c7c39659529bd460f7c593e9bf266895968569741813`
- evidence bundle:
  `evidence/f5265665304fa1d23295380dc3d735e8a3ce1f33/117f7f761850f9b4632ef9c2f8c027c123364405514061e784115ee6dcae4486/`

`python3 scripts/package_manifest.py verify --out dist/android-arm64-v8a --archive dist/ion-of-notes-0.1.0-android-arm64-v8a-debug.tar.gz --evidence <bundle>`
reported `validated packaged components: android-client-apk,
android-server-node`; the Linux server node hash (`3c9a41ff…`) is recorded as
an external runtime component not packaged in the Android archive.


## Evidence privacy and sanitization (spec 0851)

Public evidence bundles contain only sanitized material: no physical serial,
no absolute host paths, no raw system-wide logcat, and no trailing whitespace.
`evidence_bundle.py bind` filters physical application logs to lines referencing
the app, sanitizes runtime/summary metadata and normalizes copied logs before
writing `checksums.txt`; raw device details/logcat remain only in private
`target/` diagnostics. The raw R32 evidence bundle committed in c44a9907 was
removed from the current tree; rewriting that local history requires explicit
authorization.


Status/checks are validated before certification (spec 0852): physical
evidence requires `status=physical-smoke-captured`, automated lifecycle
protocol and all seven checks true; operational evidence requires
`status=passed`, valid server hashes and all required cross-node/quota
scenarios present without failure. Bundles record `evidence_protocol` version 1
and verification re-runs these checks.


## R33 final package evidence (spec 0858)

Clean final package source commit
`118b1b1a57e2b29416415950ceafeaf03cd1a56f` (`source_dirty=false`) produced
APK `9cf2f480cf0513f525ae69dd0547e8c9e51cceacd39128036d119e3fa56199b7`
(315,044,321 bytes), Android server
`21c0ed51e9ca4ddf6d8cf6716f714a97f3fa98c6d26e140e8d02aaa0d6600864`
(179,218,296 bytes) and archive
`b8bced087aba75909049f3ed6fd62051f57a9c8585466fd76d71009d567a86d0`.
The sanitized evidence run
`evidence/118b1b1a57e2b29416415950ceafeaf03cd1a56f/9cf2f480cf0513f525ae69dd0547e8c9e51cceacd39128036d119e3fa56199b7/r33-final/`
binds the physical lifecycle/edit protocol summaries (SM-X230, API 37),
Linux+Android operational rehearsal logs and checksums; verification reports
validated packaged components `android-client-apk` and `android-server-node`
and the Linux node as an observed external runtime component. Raw R32 evidence
removed from the current tree remains in prior local commit history; history
rewrite requires explicit authorization.
