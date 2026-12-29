# Spec 396 — Automated Android emulator launch and smoke test

## Purpose and evidence

The sixth review (§9.2) asked for a repeatable emulator smoke test producing
logs and a first-frame screenshot instead of treating APK packaging as runtime
verification. The recorded host has the Android SDK and emulator binary but no
installed system image/AVD, so the script must fail with an actionable
prerequisite message until one is installed.

## Acceptance criteria

- Given an `x86_64` APK and an installed system image, when
  `scripts/powershell/smoke-android.ps1` runs, then it boots a dedicated-port headless
  emulator, waits for boot completion, installs and launches the NativeActivity,
  verifies the process remains alive, captures logcat and a first-frame PNG,
  writes `summary.json` and stops the emulator on every exit path.
- Given a missing system image, when the script runs, then it stops before
  launching the emulator and explains the required `sdkmanager` image.
- The Android build documentation records the smoke command, evidence paths and
  the current runtime readiness honestly.
- Automated tests guard the script steps, manifest package/activity and docs.

## Test scenarios (written before implementation)

- `tests/android.rs` — `android_smoke_script_requires_emulator_and_captures_evidence`.
- Platform boundary/data-directory/reopen regressions introduced with the
  shared platform module used by the smoke prerequisite.

## Design

Add `scripts/powershell/smoke-android.ps1` using SDK `adb`, `emulator`, and `avdmanager`;
capture binary screenshots via redirected stdout, write JSON evidence under
`target/android/smoke/`, and fail on fatal logcat lines. Share the Android data
directory/profile rules through `src/app/platform.rs` so the same contract is
testable without an emulator.

## Plan / tasks

- [x] Add the emulator smoke script with evidence capture and cleanup.
- [x] Add Android static/build-doc regression tests.
- [x] Document the prerequisite, command and evidence files.
- [x] Run the Android test suite and commit; record runtime verification as
  pending an installed system image.

## Verification

- Green, `cargo test --locked --no-default-features --test android` — 4 passed
  covering script structure, platform capabilities, data-directory preparation
  and profile recovery after reopen.
- Limitation: no Android system image/AVD is installed on the recorded host, so
  the script's emulator launch and screenshot capture were not executed here;
  runtime verification remains pending.

## Follow-up verification (2026-12-20)

With the `Samsung_Galaxy_Tab_A11_Plus` AVD installed, the script completed
successfully after fixing Android wgpu device limits/debug flags and adding
transient adb retries: `summary.json` has status `runtime-smoke-captured`, the
process remained alive, logcat was clean for the app and a 1200x1920
`first-frame.png` was captured. Device touch/IME/lifecycle checks remain
pending operational verification.
