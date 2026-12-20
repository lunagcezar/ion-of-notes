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
| 4 | Emulator launch and first frame | Pending (**Runtime verified** not reached) | `scripts/smoke-android.ps1` exists; no SDK system image/AVD is installed on the recorded host |
| 5 | Editing and persistence after restart | **Integration verified** (headless); **Runtime verified** pending | Shared profile reopen and corrupt-document fallback in `tests/android.rs`; on-device edit/restart not run |
| 6 | Lifecycle pause/resume and recovery | **Integration verified** (policy); **Runtime verified** pending | `LifecycleEvent` policy and session flush tests; real background/foreground/process-kill not run |
| 7 | Touch, soft keyboard, accessibility and density on device | Partial (**Integration verified** headless); **Runtime verified** pending | Tablet visual matrix at scales 1.0/1.5/2.0 in `tests/visual_matrix.rs`; real touch/IME/accesskit/density changes not run |
| 8 | Real-device validation and release approval | **Deferred** | Requires an emulator/system image and physical tablet smoke with network, storage and lifecycle checks |

## Verification commands

```powershell
cargo test --locked --no-default-features --test android --test docs
cargo test --locked --features desktop --test visual_matrix android_tablet_densities_keep_controls_visible_accessible_and_keyboard_ready
pwsh -File scripts/build-android.ps1 -Abi both -Profile debug
pwsh -File scripts/smoke-android.ps1 -Avd ion-of-notes-smoke
```

## Release decision

**Not release ready for Android runtime claims.** The release may ship build
artifacts only with the honest status *Build verified; Runtime verified
pending* until levels 4-8 pass on an emulator and physical tablet. The next
required evidence is `scripts/smoke-android.ps1` output (emulator log, logcat
and `first-frame.png`) followed by editing, restart, background/foreground and
touch/IME checks on a device.
