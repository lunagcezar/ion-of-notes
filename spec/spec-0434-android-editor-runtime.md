# Spec 434 — Android editor runtime

## Purpose and evidence

The sixth review requires runtime evidence for the Android editor. Specs 396,
397 and 399 verify emulator startup and the shared persistence and input
policies. Exercise the shipped Android editor with touch and a real activity
restart on a disposable emulator.

## Acceptance criteria

- Given a fresh Android profile, when the user chooses local storage, edits a
  page, and restarts the process, then reopening that page shows the edit.
- Given the open editor, when the activity goes to the background and returns,
  then the same page remains interactive.
- Given the emulator display changes orientation or density, when the editor
  renders again, then the activity remains visible and responsive.

## Test scenarios

- Build and install the x86_64 NativeActivity APK on an API 36 emulator.
- Verify cold launch, touch navigation and entry, background/foreground,
  process replacement, durable reopen, and live viewport changes.
- Retain the first frame, edit and restart captures, app log and exact commands
  as runtime evidence.

## Plan

- [x] Exercise the Android executable on an isolated AVD.
- [x] Record the covered scenarios and any separate unresolved device checks.
- [x] Run the project quality gate.

## Verification

Red, API 36 x86_64 Pixel Tablet AVD, 1200×1920 at 240 dpi on Windows WHPX with
SwiftShader. The original APK displayed the seed workspace, failed to render
the onboarding dialog, and left the captured workspace unchanged after touch
input. A cold launch with the tablet dimensions produced the same result.

Green, same AVD and build with the OpenGL ES backend. Onboarding rendered,
local workspace setup completed, touch opened Notes, and the system keyboard
inserted and deleted text. Home sent the editor to the background. Bringing
the task back preserved the process and the open page. Force-stop and cold
launch replaced the process, and opening Notes displayed the saved marker
`AndroidRuntimeVerifieXe`. A live switch to 280 dpi and landscape resized the
open editor to 1920×1200. It continued receiving navigation and swipe gestures.

`./scripts/powershell/quality.ps1` passed 732 tests and all static checks. The current
source built and passed APK signature verification for both ARM64 and x86_64.

Reproduce on a disposable API 36 tablet AVD with `adb` connected to its serial.

1. Build with `pwsh -File scripts/powershell/build-android.ps1 -Abi x86_64`. Install the
   resulting APK with `adb -s <serial> install -r <apk>` and launch with
   `adb -s <serial> shell am start -W -n com.ionofnotes.app/android.app.NativeActivity`.
2. Choose **Use a local workspace**, open **Notes**, then tap a paragraph.
   Type and delete characters with the system keyboard. Confirm the edited
   paragraph while the keyboard is visible.
3. Send `adb -s <serial> shell input keyevent KEYCODE_HOME` and relaunch.
   Check the page and compare `adb -s <serial> shell pidof com.ionofnotes.app`
   before and after. Run `adb -s <serial> shell am force-stop com.ionofnotes.app`,
   relaunch, reopen Notes, and confirm the marker remains under a new PID.
4. Change density with `adb -s <serial> shell wm density 280` and rotate with
   `adb -s <serial> shell wm user-rotation lock 1`. Confirm the new viewport
   and navigate to another page by touch.

The existing startup smoke is opt-in because it needs Android SDK tooling
and an emulator. The editor smoke uses visual assertions on its screenshots.
Physical tablets, IME preedit composition, unacknowledged edits on background,
network interruption, large-document memory and device accessibility need
their own runtime evidence.
