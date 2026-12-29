# Spec 400 — Android release readiness matrix

## Purpose and evidence

The sixth review (§9.2) supplied a readiness table and required honest
separation of build, integration, runtime and operational evidence. Android
build artifacts exist but no emulator/device runtime smoke has been executed on
the recorded host. Record the level-by-level matrix and release decision in one
document guarded by a test.

## Acceptance criteria

- `docs/operations/android-release-readiness.md` lists levels 1-8 with readiness labels,
  evidence and blockers, using the shared readiness vocabulary.
- Levels 4-8 are not marked runtime/operationally verified; the release
  decision explicitly states Android runtime claims are not release ready.
- `docs/operations/android-build.md` links the readiness matrix and `tests/android.rs`
  enforces its required rows, pending statuses and decision text.

## Test scenarios (written before implementation)

- `tests/android.rs` — `android_release_readiness_matrix_keeps_runtime_pending_honest`.

## Design

Keep the matrix as the single status source for Android release decisions;
link it from `docs/operations/android-build.md` and `docs/index.md` later during final
documentation reconciliation. Tests reject a claim of completed runtime
verification while no emulator/device evidence exists.

## Plan / tasks

- [x] Write the level-by-level Android release readiness matrix.
- [x] Link it from the Android build guide.
- [x] Add the readiness honesty regression test.
- [x] Run Android/docs tests and commit.

## Verification

- Green, `cargo test --locked --no-default-features --test android --test docs`.
- Limitation: the matrix is documentation plus automated honesty checks; no
  emulator or physical-device evidence exists yet, so levels 4-8 remain
  pending exactly as recorded.

## Follow-up verification (2026-12-20)

The Samsung Galaxy Tab A11+ AVD produced launch/first-frame evidence through
`scripts/powershell/smoke-android.ps1`; level 4 moved to Runtime verified. Levels 5-8
remain pending on-device operational verification; see
`docs/operations/android-release-readiness.md`.
