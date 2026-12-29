# Spec 0673 — Package client and server binaries for Linux, Android and Windows

## Purpose and evidence

The user requested build/packaging scripts (native or Docker) for Linux,
Android and Windows where possible, targeting two main binaries per platform:
the Ion of Notes Client and the Ion of Notes Server.

## Scope

Add bilingual packaging scripts (`package-linux`, `package-android`,
`package-windows`) in `scripts/bash` and `scripts/powershell`:

- Linux: native desktop client + headless server (default features
  `--no-default-features --features native-tray`) or an optional
  `--docker-server` exported server image; tar.gz archive.
- Android: signed NativeActivity APK client + cross-compiled Android server
  executable with NDK linker; manifest with install commands.
- Windows: native `.exe` build on Windows, MinGW-w64 cross-compile from
  Linux/macOS or `--docker` builder (`packaging/windows/Dockerfile`).
- Every package writes `dist/<platform>/` with both main artifacts, licenses,
  shared dictionaries, `manifest.json` (kind/size/SHA-256) and `SHA256SUMS`,
  plus a compressed archive.
- Document commands, outputs and verification in
  `docs/operations/packaging.md`, `scripts/README.md`, README and docs index.

## Acceptance criteria

- Linux and Android scripts produce valid packages from this checkout; PowerShell
  counterparts parse and the Linux package runs through both bash and pwsh.
- Android package contains `ion-of-notes.apk` and a valid Android ELF
  `ion-of-notes-server`, both listed in the manifest/SHA256SUMS.
- Windows script contains native, cross and Docker paths; Docker builder file
  is present and native/cross paths fail with actionable guidance only when
  the host lacks the required toolchain.
- Documentation drift tests enforce counterparts, manifest/checksum markers
  and the packaging guide.

## Test scenarios

`tests/docs.rs::scripts_are_grouped_by_language_with_bilingual_counterparts`
extended with packaging pairs; package runs recorded in verification.

## Verification

- `bash scripts/bash/package-linux.sh --profile debug` built the client and
  server (`native-tray,postgres,redis`), wrote `dist/linux-x86_64/` plus
  `dist/ion-of-notes-0.1.0-x86_64-unknown-linux-gnu-debug.tar.gz`; `sha256sum
  -c SHA256SUMS` passed and the packaged server answered `/health` with `ok`.
- `pwsh -File scripts/powershell/package-linux.ps1 -Profile debug -SkipBuild
  -OutputDir dist/ps-linux` produced an equivalent package whose `SHA256SUMS`
  verified (temporary output removed).
- `bash scripts/bash/package-android.sh --profile debug --abi arm64-v8a`
  built the signed APK and the Android aarch64 server with
  `--features postgres,redis`; `apksigner verify` reported v3 valid, `file`
  reported an Android 24 PIE executable, `sha256sum -c SHA256SUMS` passed.
- `src/lib.rs` now compiles the NativeActivity `android` module only when the
  `android` (or `desktop`) feature is enabled, so the server-only Android
  binary builds with `--no-default-features`.
- Windows packaging requires the native Windows runner, MinGW-w64 linker or
  the `--docker` builder (`packaging/windows/Dockerfile`); the non-Docker
  cross path was not executed on this host because no MinGW toolchain is
  installed.
- `cargo test --offline --test docs` passed (20 tests).
