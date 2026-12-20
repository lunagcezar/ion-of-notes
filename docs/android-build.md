# Android tablet target (spec 361)

The first Android target is a **tablet** (large screen, landscape), keeping the
desktop sidebar + content layout instead of adapting it for phones yet. Phone
layout is a later case: small screens will need some chrome/elements hidden or
re-organized after a dedicated study.

## Verified environment (2026-12-19)

- Android SDK at `C:\Users\Luna\AppData\Local\Android\Sdk`
  (platform `android-37.0`, build-tools `36.0.0`/`38.0.0-rc2`, emulator).
- NDK `30.0.16248370` at `<sdk>\ndk\30.0.16248370`.
- Rust Android targets installed: `aarch64-linux-android`,
  `x86_64-linux-android`.
- JDK 25 (`JAVA_HOME` set) provides `keytool`; APK signing uses the standard
  `~/.android/debug.keystore` (created on first build, never committed).
- Verified locally: `arm64-v8a` and `x86_64` debug APKs build, package
  `lib/<abi>/libion_of_notes.so`, declare `android.app.NativeActivity` with
  landscape support and pass `apksigner verify`. No system image/AVD is
  installed yet, so emulator/device runtime smoke is still pending.

## Readiness status

Using the repository readiness vocabulary (`spec/README.md`):

| Level | Status | Evidence |
| ----- | ------ | -------- |
| Designed | Complete | [ADR-022](adr-022-android-eframe-spike.md) |
| Implemented | Complete | `scripts/build-android.ps1`, `android/AndroidManifest.xml`, `src/android.rs` |
| Build verified | Complete | Signed debug APKs built for `arm64-v8a` and `x86_64`; `apksigner verify` passed |
| Integration verified | Partial | Desktop/shared unit and integration suites cover reusable boundaries; Android-specific runtime integration is pending |
| Runtime verified | Pending | Requires an installed emulator image or device launch, first frame, editing and restart checks |
| Operationally verified | Pending | Requires device lifecycle, storage and network recovery checks |

See [Android release readiness](android-release-readiness.md) for the full
level-by-level matrix and current release decision.

## Build

```powershell
pwsh -File scripts/build-android.ps1 -Abi arm64-v8a -Profile debug
pwsh -File scripts/build-android.ps1 -Abi x86_64 -Profile debug
# or -Abi both; output defaults to target/android/ion-of-notes.apk
```

The script sets the NDK linker/CC/AR environment, builds the Rust `cdylib`
with `--no-default-features --features android`, packages
`lib/<abi>/libion_of_notes.so` with the NativeActivity manifest
(`android/AndroidManifest.xml`), zipaligns and signs a debug APK with
`aapt2`/`zipalign`/`apksigner` from the installed build-tools.

## Target shape

- NativeActivity (`android:hasCode="false"`) loads `libion_of_notes.so` and
  calls `android_main`; there is no Java UI, no WebView and no Gradle project.
- eframe uses `android-native-activity` (accesskit is disabled on Android
  because eframe restricts it to game-activity).
- Data paths use the app's internal data directory via
  `ION_OF_NOTES_DATA_DIR` (set by `android_main` from
  `AndroidApp::internal_data_path()`); session storage remains the existing
  private file path under that directory.
- Desktop-only file/clipboard APIs are stubbed on Android (`ui/platform.rs`):
  dialogs return no selection and clipboard paste reports unavailable until
  native SAF/clipboard integrations are added.
- Tablet layout: full desktop sidebar/content layout, landscape orientation;
  phone/mobile layout and its hidden-element study are not part of this slice.

## First run

Install the APK on a tablet/emulator (`adb install -r target/android/ion-of-notes.apk`)
and launch `ion-of-notes`. A local workspace starts in the app's internal data
directory; connect to a self-hosted server through Settings → Server (the
server must be reachable over HTTPS/WSS, or loopback only with an explicit
development setup).

See `docs/adr-022-android-eframe-spike.md` for the original spike and the
follow-up status.

## Platform capabilities (spec-398)

The shared boundary in `src/app/platform.rs` declares what each target supports
before presentation code calls a native API:

| Capability | Desktop | Android |
| --- | --- | --- |
| File dialogs | yes | no (SAF integration pending) |
| Clipboard image/text | yes | no |
| External video player | yes | no |
| Native credential store | yes | no (private-file fallback) |
| Custom window chrome | yes | no |
| Keyboard shortcuts | yes | physical keyboard optional |
| Touch input / soft keyboard | no | yes |

Unsupported capabilities return explicit empty/unavailable results. The
compiled target remains the authority for dependency selection; runtime code
checks the capability descriptor before entering native APIs. New native
integrations should add a capability field and test rather than adding an
ad-hoc `cfg(target_os = "android")` branch in presentation modules.

## Lifecycle and persistence (spec-397)

Android uses the shared local profile under the app's internal data directory.
`src/app/platform.rs` owns the lifecycle policy (`Background` and `Terminate`
with pending edits require `FlushPending`, `Foreground` does not) and rejects
non-directory/symlinked data roots. The shared desktop session flushes its
ordered persistence worker before replacement or close; reopening recovers
acknowledged pages and opens a corrupt durable document as a temporary preview
without overwriting the original bytes. These paths are covered by
`tests/android.rs`; native pause/resume and process termination on a running
device remain **Runtime verified** pending an installed emulator image.

## Touch, keyboard, accessibility and density (spec-399)

The shared production-frame harness verifies Android tablet landscape sizes at
scales 1.0, 1.5 and 2.0 in `en`, `pt-BR` and `eo`: primary actions remain
visible and unclipped, accesskit exposes named Share/More actions without
unnamed buttons, and a keyboard event opens the localized Settings surface.
`app/platform.rs` exposes the 44-logical-pixel touch-target predicate and the
Android touch + soft-keyboard input profile. Real touch injection, IME
composition, screen-reader behavior and live density/orientation changes
remain runtime-pending until an emulator/device is available.

## Emulator smoke test (spec-396)

```powershell
pwsh -File scripts/smoke-android.ps1 -Avd ion-of-notes-smoke -TimeoutSeconds 180
```

The script builds the `x86_64` APK when missing, requires an installed SDK
system image (it fails with the `sdkmanager` command when none is present),
boots a headless emulator on a dedicated port, installs and launches the
NativeActivity, waits for the process to stay alive, rejects `AndroidRuntime`
or startup failures in logcat, captures the first frame with `screencap`, and
writes `target/android/smoke/summary.json` plus emulator/logcat/screenshot
evidence. It stops the emulator on every exit path. On the recorded host no
system image is installed, so the script's prerequisite failure is the current
evidence until an image is added; runtime verification remains pending.
