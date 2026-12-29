# Android release readiness (spec-400)

Using the repository readiness vocabulary in `spec/README.md`, this matrix
records what is proven and what still blocks an Android release. Build evidence
is not runtime or operational verification.

## Readiness levels

| Level | Scope | Readiness | Evidence / blocker |
| ----- | ----- | --------- | ------------------ |
| 1 | Cross-compilation to `aarch64-linux-android` and `x86_64-linux-android` | **Build verified** | NDK r30 builds via `scripts/powershell/build-android.ps1`; “verified locally” in `docs/operations/android-build.md` |
| 2 | APK packaging with NativeActivity manifest | **Build verified** | `lib/<abi>/libion_of_notes.so`, `android/app.NativeActivity`, landscape declaration |
| 3 | Debug signing and manifest verification | **Build verified** | `apksigner verify` on both ABIs |
| 4 | Emulator launch and first frame | **Runtime verified** | `Samsung_Galaxy_Tab_A11_Plus` AVD launch succeeded with `scripts/powershell/smoke-android.ps1`; process alive, 1200x1920 `first-frame.png`, summary and logcat captured |
| 5 | Editing and persistence after restart | **Runtime verified** on the emulator | Edits saved through the NativeActivity editor survived force-stop, a new process and reopening Notes. [Spec 434](../../spec/spec-0434-android-editor-runtime.md) |
| 6 | Lifecycle pause/resume and recovery | **Runtime verified** for resume and persisted edits | Home and foreground kept the open page. Committed text survived process replacement. Flush of unacknowledged edits needs runtime evidence. [Spec 434](../../spec/spec-0434-android-editor-runtime.md) |
| 7 | Touch, soft keyboard, accessibility and density on device | **Runtime verified** for tablet touch, key insertion and deletion, density and rotation | System keyboard and live display changes on API 36. IME preedit, device screen reader and physical touch target checks remain pending. [Spec 434](../../spec/spec-0434-android-editor-runtime.md) |
| 8 | Real-device validation and release approval | **Deferred** | Requires physical tablet smoke with network, storage and lifecycle checks; emulator orientation lock is ignored at targetSdk 36. Use the [physical validation protocol](android-physical-validation.md) and attach evidence before approval |

## Physical validation protocol

[`docs/operations/android-physical-validation.md`](android-physical-validation.md)
defines the required physical-device checks: IPA/constructed-script IME
preedit, TalkBack accessibility, touch targets, rotation, background/terminate
with unacknowledged edits, HTTPS reconnect, history restore and complete
backup/restore evidence. The protocol is **Deferred** until a physical tablet
is available; no emulator run substitutes for it.

## Verification commands

```powershell
cargo test --locked --no-default-features --test android --test docs
cargo test --locked --features desktop --test visual_matrix android_tablet_densities_keep_controls_visible_accessible_and_keyboard_ready
pwsh -File scripts/powershell/build-android.ps1 -Abi both -Profile debug
pwsh -File scripts/powershell/smoke-android.ps1 -Avd ion-of-notes-smoke
```

## Release decision

Android release approval remains pending. Build evidence and the emulator
editor smoke cover startup, touch, keyboard entry, acknowledged edit recovery
and display changes. Physical tablet validation, unacknowledged edit recovery,
IME preedit and device accessibility remain open. The live app reconnected and
received a peer edit after a loopback server restart in the Android emulator.
Physical device network checks remain pending. [Spec 436](../../spec/spec-0436-android-network-runtime.md)
