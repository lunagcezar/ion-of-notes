# ADR-022 - Android native build spike and NDK blocker

- **Status:** Accepted (spike; production Android build deferred)
- **Date:** 2026-12-19
- **Related:** `spec-361`, `docs/android-build.md`, `docs/adr-020-web-ui-strategy.md`

## Context

The person asked whether the native eframe/egui desktop UI can target Android
to avoid writing a second UI. The Android SDK is available in the development
environment, but a native Rust Android build needs an NDK, an Android Rust
target and a Gradle/cargo-apk/xbuild scaffold. The existing desktop UI is a
frameless 1322x861 mouse/keyboard layout with desktop-only dialogs, clipboard
and spellcheck paths.

## Decision

Keep Android as an explicit **spike**: document prerequisites and check the
local toolchain before promising an app. `scripts/android-spike.ps1` detects
the SDK, NDK, target and candidate build tools and exits with an actionable
message when the NDK is missing (the verified local blocker).

The first usable target, when the NDK is installed, is a minimal remote-mode
screen using the existing `Client`/remote transport, with touch, IME and
pause/resume findings recorded before any mobile UX investment. `/app` remains
the lightweight DOM/PWA path (ADR-020); a WebView wrapper is not selected.

## Consequences

- No desktop build behavior changes and no Android dependency is added to the
  default Cargo build.
- Installing the NDK and adding the Android target scaffold are the explicit
  next steps; until then the spike is honestly recorded as blocked rather than
  claiming Android support.
- Full mobile layout, file pickers and Play Store signing remain future work.
