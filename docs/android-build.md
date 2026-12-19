# Android native build spike (spec 361)

The native eframe/egui Android target is a **spike, not a shipped client**.
This document records the verified local prerequisites and the steps needed
before promising an Android build.

## Local environment (verified 2026-12-19)

- Android SDK is installed at `%LOCALAPPDATA%\Android\Sdk` (`adb`, platforms,
  build-tools and emulator directories exist).
- No Android NDK was present under `<sdk>\ndk` during the spike, so compiling
  the native Rust target is **blocked on installing the NDK side-by-side**.
- The host Rust toolchain has only `x86_64-pc-windows-msvc`; add
  `rustup target add aarch64-linux-android`.
- `cargo-apk`/`xbuild`/`cargo-ndk` and a Gradle/Android scaffold are not yet
  part of this repository.

## Commands

```powershell
pwsh -File scripts/android-spike.ps1
rustup target add aarch64-linux-android
```

Install the NDK with Android Studio's SDK Manager or `sdkmanager "ndk;27.x"`,
set `ANDROID_NDK_HOME`, and choose `cargo-apk` (Gradle project) or
`xbuild`/`cargo-ndk` during the next spike session. The desktop build and the
server-only build remain independent of Android.

## Architecture notes for the follow-up

- The app should launch as a remote client first, reusing `Client` and
  `remote.rs` over HTTPS/WSS; local in-process mode is optional and must not
  expose a listening server daemon on a phone.
- The existing frameless 1322x861 sidebar/content layout is not mobile-ready;
  touch targets, safe-area insets, virtual keyboard/IME and pause/resume flush
  need a real mobile layout.
- `rfd`/`arboard` file/clipboard dialogs, spellcheck dictionary paths and
  desktop-only crates need a target/feature split before Android compilation.
- No APK, Gradle cache, SDK path or signing key is committed.

See `docs/adr-022-android-eframe-spike.md` for the decision record.
