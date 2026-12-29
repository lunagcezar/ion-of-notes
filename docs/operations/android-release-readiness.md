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
| 8 | Real-device validation and release approval | **Partial — physical smoke verified; manual release checks pending** | Spec 0675 verified clean install, first frame, touch/soft-keyboard input and persistence across force-stop/relaunch on a Samsung Galaxy Tab A11+ Wi-Fi (`SM-X230`, API 37, 1920x1200); see [physical validation protocol](android-physical-validation.md). IME preedit, TalkBack, unacknowledged edit flush, offline conflict, history restore and backup/export checks remain open before release approval |

## Physical validation protocol

[`docs/operations/android-physical-validation.md`](android-physical-validation.md)
defines the required physical-device checks: IPA/constructed-script IME
preedit, TalkBack accessibility, touch targets, rotation, background/terminate
with unacknowledged edits, HTTPS reconnect, history restore and complete
backup/restore evidence. Automated ADB smoke is now verified on the physical tablet (spec 0675); the
remaining manual checks in the protocol still require physical evidence and no
emulator run substitutes for them.

## Verification commands

```powershell
cargo test --locked --no-default-features --test android --test docs
cargo test --locked --features desktop --test visual_matrix android_tablet_densities_keep_controls_visible_accessible_and_keyboard_ready
pwsh -File scripts/powershell/build-android.ps1 -Abi both -Profile debug
pwsh -File scripts/powershell/smoke-android.ps1 -Avd ion-of-notes-smoke
pwsh -File scripts/powershell/smoke-android-physical.ps1 -Serial <serial>
```

## Release decision

Android release approval remains pending. Build evidence, the emulator editor
smoke and the physical tablet smoke (spec 0675) cover startup, touch, keyboard
entry, local persistence and display basics. The remaining manual physical
checks — IME preedit, TalkBack accessibility, unacknowledged edit recovery,
offline conflict, history restore and backup/export restore — remain open. The live app reconnected and
received a peer edit after a loopback server restart in the Android emulator.
Physical device network checks remain pending. [Spec 436](../../spec/spec-0436-android-network-runtime.md)
