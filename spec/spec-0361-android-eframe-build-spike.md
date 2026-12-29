# Spec 361 - Android build spike with eframe/egui on the NDK

Prove whether the native eframe/egui desktop UI can be built and launched on
Android for a remote workspace, and record a go/no-go decision before any
product investment. The Android SDK is available in the development
environment; the spike verifies the NDK/emulator/toolchain requirements and
documents them without committing machine-specific paths.

## Purpose and scope

- Build a minimal Android target of the existing Rust application/UI using the
  winit/eframe Android backend, a pinned Android SDK/NDK and a documented
  Gradle/cargo-apk/xbuild workflow (choose one after evaluating support).
- Launch on an emulator or device (if available): sign-in/remote connect screen
  or a small real screen using the existing `Client`/model, touch input and
  one save round trip.
- Exercise lifecycle basics: start, pause/resume, configuration changes if
  relevant, background/foreground reconnect or safe state retention, and
  on-screen keyboard for one text field.
- Identify concrete gaps: desktop-only crate/feature leakage (files, clipboard,
  spellcheck assets, fonts, storage paths), layout/insets/touch targets,
  transport (HTTPS/WSS), session persistence, and release/CI implications.
- Record an ADR with the decision (pursue native Android or keep `/app` PWA),
  the supported ABIs, minimum Android version, dependency/audit impact and
  staged follow-up plan; link it from docs.
- Out of scope: shipping a Play Store app, full mobile redesign, embedded
  server daemon, Android Keystore integration (spec 362), signing keys.

## Evidence

- `Cargo.toml` has a default `desktop` feature that pulls eframe/egui/winit,
  rfd, arboard, image/resvg, Windows-specific and Wayland/X11 dependencies;
  `eframe` currently uses the `wgpu` feature set.
- `docs/adr/adr-001-stack-evaluation.md` declined Tauri/WebView; ADR-020 keeps
  `/app` as the DOM web client.
- The desktop window is frameless 1322×861 with custom titlebar/shortcuts;
  remote transport lives in `src/remote.rs` and local mode is in-process.
- Android SDK is available locally; Docker is available for auxiliary
  PostgreSQL/Redis tests if the spike needs a remote server.

## Acceptance criteria

- Given a documented Android prerequisite section, when a developer follows it
  on a machine with Android SDK/NDK, then the commands install/build a debug
  APK or fail with an explicit, actionable prerequisite message (no hidden
  machine paths committed).
- Given the spike builds, when the APK starts on a supported emulator/device,
  then it displays the minimal real screen and performs at least one
  authenticated remote API round trip over HTTPS (or documented local dev
  setup) without crashing on start/resume.
- Given a text field focused on Android, when the soft keyboard appears, then
  the field remains usable or the exact blocker is recorded with evidence;
  touch scrolling/selection works for the tested screen.
- Given a pause/resume cycle, when the app returns, then pending state is
  preserved or flushed and the exact lifecycle limitation/reconnect behavior
  is documented.
- Given the build graph, when Android target dependencies are enabled/disabled,
  then the existing desktop and server-only builds still compile and tests pass;
  desktop-only dependencies are feature/target-gated rather than unconditionally
  linked.
- Given the spike result, then an ADR records go/no-go, toolchain versions,
  supported SDK/NDK minimum, tested ABI/emulator, unresolved blockers and the
  follow-up specs needed for real mobile UX; if the spike is blocked, the ADR
  records the exact failing prerequisite rather than claiming support.
- Given CI, then an opt-in Android build job/script is provided if the toolchain
  is reproducible; the default test gate does not require Android SDK.

## Test scenarios (written before implementation)

1. Cargo/build check: `cargo test --no-default-features`, desktop test subset
   and `cargo check` for the Android target (toolchain-gated) prove feature
   isolation; architecture test guards desktop-only imports.
2. Build script/local smoke: documented command produces a debug APK; record
   artifact/line evidence in the spec result or ADR.
3. Emulator/device smoke (manual/opt-in): launch, sign in or connect, edit/save
   one block/field, pause/resume; capture screenshot/logcat if available.
4. Documentation check: prerequisite doc commands and ADR links pass
   `tests/docs.rs`/doc checks.

## Design

- Prefer a `mobile`/`android` feature or target-specific dependency split over
  enabling Android in the default desktop build; keep `WorkspaceApi`/`Client`
  transport isolated and use the remote client from the app.
- Start with remote mode only; local in-process mode can follow if storage and
  lifecycle requirements are clear.
- Do not commit SDK/NDK paths, keystores, generated Gradle caches or APKs; ignore
  them and document environment variables.

## Plan

- [ ] Probe installed Android SDK/NDK versions and pick the supported build
  workflow; add a minimal target scaffold and CI/local script.
- [ ] Feature-gate desktop-only crates; get desktop/server builds and tests
  compiling alongside the Android target.
- [ ] Launch the minimal real screen on emulator/device and record lifecycle,
  IME, layout and transport findings.
- [ ] Write the Android ADR with go/no-go and follow-up scope; update docs and
  architecture guard tests.

## Verification

- Recorded commands produce a debug APK on the local toolchain and the minimal
  screen performs the documented round trip; desktop/core test gates remain
  green; ADR and prerequisite docs are linked and reproducible.
