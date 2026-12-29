# Spec 326 - Upstream Yrs dependency

Return Yrs to the crates.io dependency and remove the vendored source copy and
its downstream patch. The local patch changed only `SplittableString`'s
in-memory storage from `smallstr` to `compact_str`; it did not change the Yjs
encoding or the API used by this project.

## Acceptance criteria

- Given the Cargo manifest and lockfile, when dependencies resolve, then `yrs`
  0.28.2 comes from crates.io and no `vendor/yrs` copy or local patch exists.
- Given the published Yjs update compatibility test, when it runs against the
  upstream crate, then the same bytes decode and Unicode positions work.
- Given the security gate, when Cargo Audit runs, then `RUSTSEC-2026-0215` is
  the only documented temporary exception (`.cargo/audit.toml`), tracked by
  upstream issue #755, and no vulnerabilities or other warnings remain.
- Given the Docker and release packaging, when they build, then they no longer
  copy or ship a vendor Yrs license file while the other third-party licenses
  remain present.

## Test scenarios and plan

1. Replace the path dependency with `yrs = "0.28.2"`, refresh `Cargo.lock`,
   remove `vendor/yrs`, and update Dockerfile, `.dockerignore`, GitLab/release
   packaging and `THIRD_PARTY_NOTICES.md`.
2. Add `.cargo/audit.toml` with the tracked advisory exception and wire the same
   exception into the CI audit action; update testing and security
   documentation.
3. Run formatting, both clippy profiles, the CRDT and full test suites,
   `cargo audit --deny warnings`, documentation checks and the container build.

## Verification

- `Cargo.toml` uses `yrs = "0.28.2"` from crates.io; `Cargo.lock` resolves
  `yrs 0.28.2` and `smallstr 0.3.1` from the registry, with no `compact_str`
  or vendor source.
- `cargo fmt --check`, both `-D warnings` clippy passes, all 624 tests in a
  serial `cargo test --locked --all-targets` run and `scripts/powershell/check-docs.ps1`
  pass.
- `cargo audit --deny warnings` passes locally and in the GitLab Linux
  container with `.cargo/audit.toml` supplying the `RUSTSEC-2026-0215`
  exception (696 dependencies scanned; zero reported vulnerabilities or
  warnings).
- The server container builds with exit 0, keeps the non-root `ion` user and no
  longer ships a vendor Yrs license file.
