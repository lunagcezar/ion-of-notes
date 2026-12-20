# Android release readiness (spec-400)

Using the repository readiness vocabulary in `spec/README.md`, this matrix
records what is proven and what still blocks an Android release. Build evidence
is not runtime or operational verification.

## Readiness levels

| Level | Scope | Readiness | Evidence / blocker |
| ----- | ----- | --------- | ------------------ |
| 1 | Cross-compilation to `aarch64-linux-android` and `x86_64-linux-android` | **Build verified** | NDK r30 builds via `scripts/build-android.ps1`; “verified locally” in `docs/android-build.md` |
| 2 | APK packaging with NativeActivity manifest | **Build verified** | `lib/<abi>/libion_of_notes.so`, `android/app.NativeActivity`, landscape declaration |
| 3 | Debug signing and manifest verification | **Build verified** | `apksigner verify` on both ABIs |
| 4 | Emulator launch and first frame | **Runtime verified** | `Samsung_Galaxy_Tab_A11_Plus` AVD launch succeeded with `scripts/smoke-android.ps1`; process alive, 1200x1920 `first-frame.png`, summary and logcat captured |
| 5 | Editing and persistence after restart | **Integration verified** (headless); **Runtime verified** pending | Shared profile reopen and corrupt-document fallback in `tests/android.rs`; on-device edit/restart not run |
| 6 | Lifecycle pause/resume and recovery | **Integration verified** (policy); **Runtime verified** pending | `LifecycleEvent` policy and session flush tests; real background/foreground/process-kill not run |
| 7 | Touch, soft keyboard, accessibility and density on device | Partial (**Integration verified** headless); **Runtime verified** pending | Tablet visual matrix at scales 1.0/1.5/2.0 in `tests/visual_matrix.rs`; real touch/IME/accesskit/density changes not run |
| 8 | Real-device validation and release approval | **Deferred** | Requires physical tablet smoke with network, storage and lifecycle checks; emulator orientation lock is ignored at targetSdk 36 |

## Verification commands

```powershell
cargo test --locked --no-default-features --test android --test docs
cargo test --locked --features desktop --test visual_matrix android_tablet_densities_keep_controls_visible_accessible_and_keyboard_ready
pwsh -File scripts/build-android.ps1 -Abi both -Profile debug
pwsh -File scripts/smoke-android.ps1 -Avd ion-of-notes-smoke
```

## Release decision

**Not release ready for full Android runtime/operational claims.** The
release may ship build artifacts with the honest status *Build verified;
Runtime verified for launch/first frame; editing, lifecycle and device checks
pending* until levels 5-8 pass on an emulator and physical tablet. Level 4
evidence is `scripts/smoke-android.ps1` (`summary.json`, `logcat.txt` and
1200x1920 `first-frame.png` on the Samsung Galaxy Tab A11+ AVD); the next
required evidence is on-device editing, restart, background/foreground,
touch/IME and network recovery checks.
