# Spec 571 — Native server tray

## Scope and evidence

Provide optional tray controls for the existing native server binary on
Windows and Linux. Preserve its headless entry point for services and
containers.

## Acceptance and tests

- Given a server launched with tray controls, when choosing administration,
  then open its browser administration interface.
- Given a running tray-managed server, when restarting or shutting down,
  then stop accepting requests and release server resources before proceeding.
- Given the headless binary, when starting its listener, then serve normally
  without desktop dependencies.

Exercise the native binary and its listener in a subprocess and verify
tray-driven lifecycle operations on available desktop hosts.

## Verification

On x86-64 Linux in WSL,
`cargo test --locked --release --no-default-features --features native-tray --test server_tray --test store`
passed. The process smoke uses the shipped binary in headless mode. The
control test opens the administration route, stops its listener, binds
the same port again, and reloads the page created before shutdown.

The Windows server executable also started with `--tray` against an
isolated profile and served `/ready` and `/admin`. Icon clicks in a Linux
graphical session remain to be exercised.

The local release builds use Rust 1.100.1 and
`--no-default-features --features native-tray`.

| Target | SHA-256 |
| --- | --- |
| x86_64-pc-windows-msvc | `10f096979d9a04ef1da1f3965aff18107cb64ace11afe614733528787fd8d1e8` |
| x86_64-unknown-linux-gnu | `2c8df9a1097e8e60c445a34abfaab11953e41233d1a01b033d1a23e9e35f197c` |

The dependency audit reported RUSTSEC-2026-0724 for `zbus 5.19.0` in
both the original and updated lockfiles.
