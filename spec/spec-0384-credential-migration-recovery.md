# Spec 384 — Remembered credential migration and recovery

## Purpose and evidence

Resolve sixth-review finding R6-07. The checked load rewrites legacy session
metadata despite being read-only. Both migrating loads ignore failure to replace
metadata after the credential store accepts the token. Logout can also suppress
a provider failure during secret cleanup.

## Acceptance criteria

- Given a legacy token file, when a checked load reads it, then it returns the
  usable credential without writing to either storage location.
- Given a successful native or fallback store write, when the metadata can be
  replaced, then migration reports completion and strips the file token.
- Given a temporarily unavailable store or a metadata replacement failure,
  when startup loads a legacy session, then it can use the original token,
  records which phase is pending and can retry. A failed write preserves the
  old metadata and cleans up only its own staging file.
- Given partial failure during logout, when cleanup runs, then both locations
  are attempted and storage failures are reported.

## Test scenarios

- Verify no provider or file writes on a checked load.
- Inject provider unavailability, metadata replacement failure and a partial
  logout failure using the public session helpers.
- Verify the native adapter and explicit fallback with an isolated profile.

## Plan

- [x] Reproduce the unintended checked write and failed cleanup behavior.
- [x] Consolidate resolution, migration and cleanup through one credential key.
- [x] Use atomic private metadata replacement and report migration outcomes.
- [x] Run the credential and desktop recovery checks, then document validation.

## Verification

- Red, `cargo test --locked --no-default-features --test credentials` — three
  passed and two failed. Checked loading wrote the legacy token to the
  credential provider and partial logout left the plaintext file in place.
- Green, `cargo test --locked --test credentials --test remote` — 25 passed,
  including retry after a Windows file-sharing failure.
- `cargo test --locked --no-default-features --test credentials system_credential_store_uses_native_store_or_private_fallback`
  passed separately with `ION_OF_NOTES_DISABLE_CREDENTIAL_STORE=0` (Windows
  Credential Manager) and `=1` (private fallback).
- `./scripts/powershell/quality.ps1` — formatting, both Clippy configurations, 474 core
  tests, 187 desktop tests and Markdown validation passed.
- `docker run --rm ion-of-notes-credential-tests:spec-384 cargo test --release --locked --no-default-features --test credentials`
  — six passed in the headless Linux builder image. Native runtime checks
  for macOS Keychain, graphical Secret Service and BSD remain pending on those
  target environments.
