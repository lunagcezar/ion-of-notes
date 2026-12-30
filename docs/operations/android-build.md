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
| Designed | Complete | [ADR-022](../adr/adr-022-android-eframe-spike.md) |
| Implemented | Complete | `scripts/powershell/build-android.ps1`, `android/AndroidManifest.xml`, `src/android.rs` |
| Build verified | Complete | Signed debug APKs built for `arm64-v8a` and `x86_64`; `apksigner verify` passed |
| Integration verified | Complete | Reusable desktop/shared suites plus Android smoke prerequisite tests; launch interception fixed in the Android entry point |
| Runtime verified | Emulator launch and editor smoke | NativeActivity rendered on the Samsung Galaxy Tab A11+ AVD. Touch, keyboard entry, durable reopening, background/foreground and live display changes passed on an API 36 Pixel Tablet AVD. [Spec 434](../../spec/spec-0434-android-editor-runtime.md) |
| Operationally verified | Complete for the physical protocol | Physical SM-X230 IME, lifecycle, offline/merge, history, export, backup/restore and TalkBack accessibility evidence (specs 0675, 0679, 0680); independent cryptographic audit remains external |

See [Android release readiness](android-release-readiness.md) for the full
level-by-level matrix and current release decision.

Runtime smoke was re-verified on 2026-12-21 with the
`Samsung_Galaxy_Tab_A11_Plus` AVD via `scripts/powershell/smoke-android.ps1`
(`runtime-smoke-captured`, evidence under `target/android/smoke`). On
2026-12-29 a connected Galaxy Tab A11+ Wi-Fi (`SM-X230`, Android 17/API 37)
passed `scripts/bash/smoke-android-physical.sh` (`physical-smoke-captured`,
evidence under `target/android/physical`) including tap editing, soft-keyboard
text input and persistence across force-stop/relaunch. Spec 0679 completed the
physical protocol checks (IME preedit/rotation, keyboard insets, background and
force-stop flush, offline retry/merge, history restore, export and backup
restore). Spec 0680 closed the TalkBack/accessibility blocker with an
AccessKit Android delegate, a semantic UI tree and verified TalkBack actions;
only the independent third-party cryptographic audit remains an external
release blocker.

## Build

```powershell
pwsh -File scripts/powershell/build-android.ps1 -Abi arm64-v8a -Profile debug
pwsh -File scripts/powershell/build-android.ps1 -Abi x86_64 -Profile debug
# or -Abi both; output defaults to target/android/ion-of-notes.apk
```

The script sets the NDK linker/CC/AR environment, builds the Rust `cdylib`
with `--no-default-features --features android`, packages
`lib/<abi>/libion_of_notes.so` plus `classes.dex` (the small
`IonActivity` NativeActivity subclass that forwards Android window insets) with
the manifest
(`android/AndroidManifest.xml`), zipaligns and signs a debug APK with
`aapt2`/`zipalign`/`apksigner` from the installed build-tools.

## Target shape

- `IonActivity` (`android:hasCode="true"`,
  `android/java/com/ionofnotes/app/IonActivity.java`) extends
  `android.app.NativeActivity` and loads `libion_of_notes.so` via
  `android_main`; it forwards status/navigation/cutout/IME `WindowInsets` to
  Rust so edge-to-edge Android 15+ layouts keep app chrome and the focused
  block inside the safe area above the keyboard. A focusable overlay
  `IonContentView` provides an `InputConnection` whose preedit/commit/backspace
  events are forwarded to egui through JNI, and `IonActivity` exposes the
  app-specific external files directory for workspace exports. There is no
  Java UI, no WebView and no Gradle project; `build-android` compiles the class
  with `javac` and converts it to `classes.dex` with `d8`.
- eframe uses `android-native-activity` (accesskit is disabled on Android
  because eframe restricts it to game-activity).
- Android does not read Windows system fonts; emoji glyphs (picker, page
  icons, reactions) prefer the Android system `/system/fonts/NotoColorEmoji.ttf`
  color font (epaint CBDT/COLR rasterization) and fall back to egui's bundled
  monochrome `NotoEmoji-Regular` and `emoji-icon-font` enabled by the
  `monochrome_emoji_fonts` feature on the `egui` dependency (spec 0676).
  Windows still prefers Segoe UI Emoji; other platforms use the bundled
  fallback.
- Android uses wgpu's OpenGL ES backend. The Vulkan backend on the tested
  emulator could present the first frame and then leave the editor frozen.
- Data paths use the app's internal data directory via
  `ION_OF_NOTES_DATA_DIR` (set by `android_main` from
  `AndroidApp::internal_data_path()`); session storage remains the existing
  private file path under that directory.
- Desktop-only file/clipboard APIs are stubbed on Android (`ui/platform.rs`):
  dialogs return no selection and clipboard paste reports unavailable until
  native SAF/clipboard integrations are added. Workspace export on Android
  writes to the app-specific external files directory
  (`/storage/emulated/0/Android/data/com.ionofnotes.app/files/`) so the result
  can be inspected or pulled with `adb`.
- Tablet layout: full desktop sidebar/content layout, landscape orientation;
  phone/mobile layout and its hidden-element study are not part of this slice.

## First run

Install the APK on a tablet/emulator (`adb install -r target/android/ion-of-notes.apk`)
and launch `ion-of-notes`. A local workspace starts in the app's internal data
directory; connect to a self-hosted server through Settings → Server (the
server must be reachable over HTTPS/WSS, or loopback only with an explicit
development setup).

See `docs/adr/adr-022-android-eframe-spike.md` for the original spike and the
follow-up status.

## Platform capabilities (spec-398)

The shared boundary in `src/app/platform.rs` declares what each target supports
before presentation code calls a native API:

| Capability | Desktop | Android |
| --- | --- | --- |
| File dialogs | yes | no |
| Clipboard images | yes | no |
| Clipboard text | yes | no |
| External video player | yes | no |
| Native credential store | yes | no (private-file fallback) |
| Custom window chrome | yes | no |
| Keyboard shortcuts | yes | no |
| Physical keyboard | yes | no |
| Touch input | no | yes |
| Soft keyboard | no | yes |
| Screen reader | yes | yes |

Unsupported capabilities return explicit empty/unavailable results. The
compiled target remains the authority for dependency selection; runtime code
checks the capability descriptor before entering native APIs. New native
integrations should add a capability field and test rather than adding an
ad-hoc `cfg(target_os = "android")` branch in presentation modules. Android
physical keyboard input is not part of the declared platform profile; a
keyboard event can still be injected in the shared headless harness to verify
keyboard-reachable controls.

## Lifecycle and persistence (spec-397)

Android uses the shared local profile under the app's internal data directory.
`src/app/platform.rs` owns the lifecycle policy (`Background` and `Terminate`
with pending edits require `FlushPending`, `Foreground` does not) and rejects
non-directory/symlinked data roots. The shared desktop session flushes its
ordered persistence worker before replacement or close; reopening recovers
acknowledged pages and opens a corrupt durable document as a temporary preview
without overwriting the original bytes. These paths are covered by
`tests/android.rs`. The editor smoke verified Android pause/resume and durable
reopen after termination on an emulator. Spec 0679 verified background/Home
flush and immediate force-stop edit durability on the physical tablet.

## Touch, keyboard, accessibility and density (spec-399)

The shared production-frame harness verifies Android tablet landscape sizes at
scales 1.0, 1.5 and 2.0 in `en`, `pt-BR` and `eo`: primary actions remain
visible and unclipped, accesskit exposes named Share/More actions without
unnamed buttons, and a keyboard event opens the localized Settings surface.
`app/platform.rs` exposes the 44-logical-pixel touch-target predicate and the
Android touch and soft-keyboard input profile. The editor smoke verified real
touch navigation, virtual keyboard insertion and deletion, and live density
and rotation changes. The [document scrolling smoke](../../spec/spec-0435-document-touch-scrolling.md)
verified swipes across block text in an overflowing document. Spec 0679
verified physical IME preedit/commit (IPA and constructed script), rotation with
preedit, keyboard inset scrolling and Back/retap reopen. Spec 0680 added the
AccessKit Android accessibility bridge (`src/ui/accessibility.rs`,
`src/android.rs`, `IonActivity.accessibilityHostView`) with named page,
sidebar, block, status, settings and overlay nodes; physical TalkBack
activation verified page switching, settings navigation/close, share close,
to-do toggling and block focus with the soft keyboard. The independent
third-party cryptographic audit remains the only external release blocker.

Physical-device evidence (spec 0675 clean install/first frame/persistence,
spec 0679 IME preedit/rotation, keyboard insets, background/force-stop flush,
offline retry/merge, history restore, export and complete backup/restore, and
spec 0680 TalkBack tree/actions) is recorded in the
[Android physical validation protocol](android-physical-validation.md).

## Emulator smoke test (spec-396)

```powershell
pwsh -File scripts/powershell/smoke-android.ps1 -Avd ion-of-notes-smoke -TimeoutSeconds 180
```

The script builds the `x86_64` APK when missing, requires an installed SDK
system image (it fails with the `sdkmanager` command when none is present),
boots a headless emulator on a dedicated port, installs and launches the
NativeActivity, waits for the process to stay alive, rejects `AndroidRuntime`
or startup failures in logcat, captures the first frame with `screencap`, and
writes `target/android/smoke/summary.json` plus emulator/logcat/screenshot
evidence. It stops the emulator on every exit path. On the recorded host, the `Samsung_Galaxy_Tab_A11_Plus` AVD ran the smoke
successfully: the process stayed alive and `target/android/smoke/first-frame.png`
(1200x1920) plus `summary.json`/`logcat.txt` were captured. The separate
[editor smoke](../../spec/spec-0434-android-editor-runtime.md) reproduces persistence
and lifecycle checks and records the remaining device scenarios.
