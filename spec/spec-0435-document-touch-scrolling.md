# Spec 435 — Document touch scrolling

## Purpose and evidence

In the spec 434 tablet smoke, a vertical swipe through page content selected
multiple blocks. The document distinguishes a finger swipe from the mouse
gesture used for cross-block text selection.

## Acceptance criteria

- Given an unfocused paragraph in an overflowing document, when a finger
  swipes through it, then the viewport scrolls without selecting blocks.
- Given a mouse press and drag across paragraphs, when the gesture completes,
  then the existing text selection behavior remains available.

## Test scenarios

- Send egui touch and translated pointer events through the production frame.
  Assert the rendered row moves and the block selection toolbar stays closed.
- Repeat the gesture on Android with an overflowing document and verify the
  editor scrolls in the native viewport.

## Plan

- [x] Reproduce cross-block selection from the synthesized touch press.
- [x] Let egui route finger scrolling while retaining mouse selection.
- [x] Run the visual matrix and the Android smoke.

## Verification

Red, native API 36 tablet at 1920×1200. In Getting Started, an upward swipe
starting on the last task row (`adb -s <serial> shell input swipe 1400 930
1400 430 450`) highlighted multiple blocks and displayed the Mixed formatting
toolbar. The evidence PNG is `26-red-native-swipe.png` in the emulator run.

Green, the same swipe on the corrected APK left the document unselected in
`27-green-native-swipe.png`. On the same running activity at 1440×720,
`adb -s <serial> shell input swipe 920 657 920 290 350` exposed the checklist
and closing quote while keeping the selection toolbar closed. The initial
and final frames are `28-before-overflow-swipe.png` and
`29-after-overflow-swipe.png` under `target/android/review6-evidence/`.

`cargo test --locked --test visual_matrix` passed all 18 scenarios.
`./scripts/powershell/quality.ps1` passed 732 tests and all static checks.
