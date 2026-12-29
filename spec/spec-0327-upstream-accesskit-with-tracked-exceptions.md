# Spec 327 - Upstream AccessKit Unix adapter

Replace the personal `nexaccess` Git fork of `accesskit_unix` with the
upstream crates.io release and remove the copied license notices. The fork
ported AccessKit's Unix adapter to zbus 6; upstream still uses zbus 5 and has
already accepted the same three informational zbus 5 advisories in its own
dependency policy.

## Acceptance criteria

- Given the Cargo manifest, lockfile and source tree, when dependencies
  resolve, then `accesskit_unix 0.24.2` comes from crates.io, no Git override
  or `nexaccess` package remains and no `vendor/nexaccess-notices` directory is
  tracked.
- Given the security gate, when Cargo Audit runs, then
  `RUSTSEC-2026-0370`, `RUSTSEC-2026-0371` and `RUSTSEC-2026-0372` are
  documented informational exceptions in `.cargo/audit.toml`, tracked by the
  upstream AccessKit zbus 6 issue, and no other warnings or vulnerabilities
  remain.
- Given the GitLab artifacts, documentation and third-party notices, when
  reviewed, then they no longer reference the removed vendor notice directory.

## Test scenarios and plan

1. Remove the `[patch.crates-io] accesskit_unix` override, refresh
   `Cargo.lock`, remove `vendor/nexaccess-notices` and update the GitLab
   artifact list and `THIRD_PARTY_NOTICES.md`.
2. Add the three zbus 5 advisory exceptions with upstream issue/PR references
   to `.cargo/audit.toml` and the GitHub audit action; update `AGENTS.md`,
   `docs/testing.md`, spec 324's historical note, the changelog and the
   deployment drift test.
3. Run formatting, both clippy profiles, the Linux desktop dependency check or
   equivalent build validation, the deployment and full test suites,
   `cargo audit --deny warnings` and documentation checks.

## Verification

- `Cargo.lock` resolves `accesskit_unix 0.24.2`, `zbus 5.19.0`, `zvariant
  5.15.1`, `zvariant_derive 5.15.1` and `zbus_names 4.3.5` from crates.io;
  no `nexaccess-*` package or `[patch.crates-io]` override remains.
- `cargo fmt --check`, both `-D warnings` clippy passes, all 624 tests in a
  serial `cargo test --locked --all-targets` run and `scripts/powershell/check-docs.ps1`
  pass.
- `cargo audit --deny warnings` passes with 709 dependencies and the four
  documented exceptions in `.cargo/audit.toml` (no other warnings or
  vulnerabilities reported).
- A Linux `cargo check --locked --all-targets` in the GitLab-equivalent
  container completed with exit 0 and no warnings, compiling upstream
  `accesskit_unix 0.24.2` with `zbus 5.19.0`.
- `vendor/nexaccess-notices` and every documentation/artifact reference to it
  are removed; only the real `vendor/dictionaries` data remains under
  `vendor/`.
