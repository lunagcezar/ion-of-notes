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
| 6 | Lifecycle pause/resume and recovery | **Runtime verified** for resume, background flush and force-stop durability | Home and foreground kept the open page. Committed text survived process replacement, and unacknowledged edits survived Home/background and immediate force-stop on the physical tablet (spec 0679). [Spec 434](../../spec/spec-0434-android-editor-runtime.md), [physical validation](android-physical-validation.md) |
| 7 | Touch, soft keyboard, accessibility and density on device | **Partial — physical IME, keyboard insets and rotation verified; TalkBack blocked** | Physical SM-X230 verified Gboard and test-IME preedit/commit, IPA/runic glyphs, keyboard inset/focused-block scroll, Back/retap reopen and rotation. TalkBack exposes only generic views without semantic labels, so accessibility remains a release blocker. [Spec 0679](../../spec/spec-0679-android-physical-validation-completion.md) |
| 8 | Real-device validation and release approval | **Partial — physical protocol verified; TalkBack and independent audit remain release blockers** | Spec 0675 verified clean install, first frame, touch/soft-keyboard input and persistence across force-stop/relaunch on a Samsung Galaxy Tab A11+ Wi-Fi (`SM-X230`, API 37, 1920x1200). Spec 0679 completed IME preedit/rotation, background/force-stop flush, offline retry and non-overlapping conflict merge, history restore, Markdown/CSV export, complete backup/restore and Windows Docker packaging evidence; see [physical validation protocol](android-physical-validation.md). TalkBack/accessibility and the independent third-party cryptographic audit remain open before release approval |

## Physical validation protocol

[`docs/operations/android-physical-validation.md`](android-physical-validation.md)
defines the required physical-device checks: IPA/constructed-script IME
preedit, TalkBack accessibility, touch targets, rotation, background/terminate
with unacknowledged edits, HTTPS reconnect, history restore and complete
backup/restore evidence. Automated ADB smoke is verified on the physical
tablet (spec 0675), and the spec 0679 evidence table records every row except
TalkBack/accessibility (a release blocker) and the external independent audit.
No emulator run substitutes for physical-device evidence.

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
smoke, the physical tablet smoke (spec 0675) and the physical protocol
completion run (spec 0679) cover startup, touch, IME preedit/commit, rotation,
keyboard insets, local persistence, background/force-stop flush, offline retry
and merge, history restore, export, complete backup/restore and packaging.
Two release blockers remain: TalkBack/accessibility semantics on the
NativeActivity/egui surface (only generic views without semantic labels are
exposed) and the independent third-party cryptographic audit required by the
E2EE production disclaimer. [Spec 436](../../spec/spec-0436-android-network-runtime.md)
