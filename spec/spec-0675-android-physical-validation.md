# Spec 0675 — Physical Android validation and system-bar safe area

## Purpose and evidence

The user provided a connected Samsung Galaxy Tab A11+ 11" (`SM-X230`, Wi-Fi,
`gta11pwifixx`, Android 17 / API 37, 1920x1200 landscape) over ADB for physical
debugging/validation, and reported that Android's status/home/back navigation
areas overlapped the application chrome.

## Scope

- Add bilingual `smoke-android-physical` scripts that clean-install the APK on
  a connected ADB device, wake/dismiss the keyguard, launch the activity, check
  process/logcat, capture `first-frame.png` and write `summary.json` plus device
  and APK hash evidence under `target/android/physical/`.
- Add `android/java/com/ionofnotes/app/IonActivity.java` extending
  `android.app.NativeActivity`; it reports `WindowInsets` system-bar and
  display-cutout insets to Rust through
  `Java_com_ionofnotes_app_IonActivity_onInsetsChanged` and loads
  `libion_of_notes`. The manifest uses `hasCode="true"` and the `IonActivity`
  component; `build-android` compiles the class with `javac` and packages
  `classes.dex` produced by `d8`.
- Feed the native insets into `egui::RawInput::safe_area_insets` through
  `eframe::App::raw_input_hook`, shrink the app root UI to `content_rect()`,
  paint the background behind system bars, and use `content_rect()` for
  dialogs/overlays so status/navigation areas never cover app chrome.
- Validate on the physical device: first frame, touch edit, soft-keyboard text
  input, local persistence across force-stop/cold relaunch, Settings and the
  new failover Server page; update Android build/readiness/physical protocol
  docs honestly with remaining manual rows.

## Acceptance criteria

- Connected-device smoke script succeeds for a valid APK and fails on missing
  device, failed install/launch, dead process, error logcat or black capture.
- On API 37 edge-to-edge, the app title bar/sidebar/content start below the
  status bar and end above the navigation bar; dialogs remain inside the safe
  area.
- Input pointer coordinates continue to align after applying safe-area insets.
- Physical evidence records clean install, first frame, edit `PhysicalCheck`
  surviving force-stop/relaunch, Settings/Server screenshots and latest APK
  SHA-256; manual protocol items remain listed as pending.
- Existing emulator smoke/launch commands use the `IonActivity` component.

## Test scenarios

- `tests/android.rs::android_physical_smoke_scripts_and_evidence_contract_are_documented`
  checks script pairs, launch component, Java native insets bridge, safe-area
  handling, manifest and docs.
- `tests/android.rs::physical_device_validation_protocol_covers_release_blockers`
  and `android_release_readiness_matrix_keeps_runtime_pending_honest` updated
  to the partial-physical status with remaining manual rows.
- `docs` and Android test targets plus existing Android platform tests.

## Verification

- `bash scripts/bash/smoke-android-physical.sh --serial RXGL80HHHSP --apk
  dist/android-arm64-v8a/ion-of-notes.apk --skip-build` passed after rebuilding
  the APK with `IonActivity` + `classes.dex`:
  `physical-smoke-captured`, PID alive, clean logcat, screenshot and summary
  under `target/android/physical/`.
- Manual ADB checks on the same device: tap "Use a local workspace", tap block,
  `adb shell input text "PhysicalCheck"`, hide keyboard, `am force-stop`, cold
  relaunch; `after-restart.png` shows the edit persisted. Settings and Server
  screenshots confirm the failover guidance and safe-area margins.
- `bash scripts/bash/package-android.sh --profile debug --abi arm64-v8a`
  rebuilt the signed APK (`apksigner verify` passed) and Android server binary.
- `cargo check --offline --all-targets` and Android/docs tests passed (see
  final gate run). Remaining manual physical checks (IME preedit, TalkBack,
  unacknowledged edit flush, offline conflict, history restore, export and full
  backup restore) stay explicitly pending in `summary.json` and release docs.
