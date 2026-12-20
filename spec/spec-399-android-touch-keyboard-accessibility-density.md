# Spec 399 — Touch, keyboard, accessibility and density verification

## Purpose and evidence

The sixth review (§9.2) listed touch targets, soft/hardware keyboard, input
modality, screen-reader accessibility and density changes as required Android
runtime checks. Without an emulator image, the shared egui interaction layer
can still be verified at tablet landscape sizes and pixel densities using the
headless production-frame harness.

## Acceptance criteria

- The platform input profile identifies Android as touch + soft keyboard and
  desktop as physical keyboard, and the shared touch-target minimum is 44
  logical pixels with an explicit predicate.
- Given representative tablet landscape viewports (1280x800@1.0,
  1600x1000@1.5, 960x600@2.0) in every supported locale, when the production
  frame renders, then Share and the sidebar page remain visible and unclipped,
  named accessibility actions include Share and More, and no accessibility
  button lacks a label.
- Given a hardware/soft keyboard event (the settings shortcut) at those
  densities, when the shared input adapter handles it, then the settings
  surface opens and exposes its localized Preferences tab.
- Android docs record what was verified headlessly and that device-level touch,
  IME composition, screen-reader and density-change checks remain runtime
  pending.

## Test scenarios (written before implementation)

- `tests/visual_matrix.rs` — `android_tablet_densities_keep_controls_visible_accessible_and_keyboard_ready`.
- `tests/android.rs` — platform input profile assertions.

## Design

Keep the shared egui viewport/input path as the single implementation. Add the
`touch_target_satisfied` predicate and input profile to `app/platform.rs`, then
extend the visual matrix with tablet landscape sizes, density scaling, accesskit
labels and the keyboard shortcut check.

## Plan / tasks

- [x] Add touch-target predicate and input profile coverage.
- [x] Add tablet density/accessibility/keyboard visual matrix regression.
- [x] Document verified and pending Android checks.
- [x] Run visual matrix, Android tests and commit.

## Verification

- Green, `cargo test --locked --features desktop --test visual_matrix android_tablet_densities_keep_controls_visible_accessible_and_keyboard_ready`.
- Green, `cargo test --locked --no-default-features --test android` — input
  profile included.
- Limitation: real touch injection, IME composition on a soft keyboard,
  device screen-reader behavior and live density/orientation changes were not
  executed without an emulator/device; they remain runtime verification.
