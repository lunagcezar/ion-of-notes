# Spec 432 — Incremental locale catalogs

## Purpose and evidence

The spec 389 headless gate loaded the old video-error translations after a
locale-only edit. A full library rebuild passed the same translation test.

## Acceptance criteria

- Given an existing core or desktop build, when a supported locale catalog
  changes, then the next Cargo invocation rebuilds the embedded translations.
- Given the original catalogs are restored, when the translation suite runs
  again, then it reads the original strings from the rebuilt library.

## Test scenarios

- Warm the core build with `tests/i18n.rs`, edit one catalog without touching
  Rust files, and check that the existing assertion observes the changed value.
- Restore the catalog and rerun the translation tests in both configurations.
  The incremental Cargo probe exercises the build artifact directly. The
  application startup path is unchanged.

## Plan

- [x] Reproduce the stale embedded catalog.
- [x] Declare the supported catalogs as compilation inputs.
- [x] Verify the incremental build and run the quality gate.

## Verification

- Red: warmed `cargo test --locked --no-default-features --test i18n
  video_viewer_localizes_file_errors_and_preserves_the_detail`. After replacing
  the English value for `video_read_failed` on disk with `Incremental catalog
  probe. %{detail}`, the same command exited 0 without recompiling and still
  returned the original value. The probe restored the original catalog bytes.
- Green: the same catalog-only edit triggered recompilation and the running
  test reported `Incremental catalog probe. denied`. After restoring the
  catalog, `cargo test --locked --no-default-features --test i18n` and
  `cargo test --locked --test i18n` each passed all eight tests.
- `./scripts/powershell/quality.ps1` passed 732 tests, formatting, Clippy and documentation
  checks. The architecture inventory test accepts CRLF checkouts.
