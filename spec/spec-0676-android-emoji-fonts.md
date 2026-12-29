# Spec 0676 — Fix missing emoji glyphs on Android

## Purpose and evidence

The user reported that emojis were missing in the Android version. On Windows
`ui::palette::install_fonts` reads `seguiemj.ttf`, but Android has no access to
Windows system fonts and egui's default fonts only include the small private
use icon set unless `monochrome_emoji_fonts` is enabled.

## Scope

Enable the `monochrome_emoji_fonts` feature on the `egui` dependency so
`FontDefinitions::default()` bundles and appends `NotoEmoji-Regular` and
`emoji-icon-font` as fallbacks for proportional and monospace families on every
platform, including Android. On Android, also load the system
`/system/fonts/NotoColorEmoji.ttf` (with `NotoColorEmoji-Regular.ttf` fallback
name) ahead of the monochrome fallback and enable `epaint`'s `color_fonts`
feature (`vello_cpu` PNG/text) so epaint rasterizes CBDT/COLR color emoji;
missing/newer glyphs still use the bundled monochrome fonts. Keep
the Windows Segoe UI/Segoe UI Emoji and Material Symbols chrome setup
unchanged. Add a regression test proving the bundled emoji fonts and
proportional/monospace fallbacks are registered, and document the Android font
behavior.

## Acceptance criteria

- `FontDefinitions::default()` contains `NotoEmoji-Regular` and
  `emoji-icon-font` and lists them in the proportional fallback chain (and
  `NotoEmoji-Regular` in monospace).
- Android APK renders emoji glyphs in the emoji picker/page icons/reactions
  without relying on host system fonts.
- Existing Windows/Linux/desktop font preference and strong family behavior is
  unchanged.

## Test scenarios

New `tests/fidelity.rs::default_font_definitions_include_bundled_emoji_fallback`.
Physical Android screenshot after rebuilding the APK (emoji picker/icon).

## Verification

- `cargo test --offline --features desktop --test fidelity` passed (7 tests),
  including `default_font_definitions_include_bundled_emoji_fallback`.
- `bash scripts/bash/package-android.sh --profile debug --abi arm64-v8a`
  rebuilt the signed APK.
- On the connected Samsung Galaxy Tab A11+ (`SM-X230`, API 37), installed the
  rebuilt APK, opened Settings → General → Workspace icon, and captured
  `target/android/physical/emoji-picker-color.png`: the People emoji grid
  renders full-color Android NotoColorEmoji glyphs (no tofu boxes). Selecting
  the grin emoji (`emoji-selected.png`) shows the color emoji as the workspace
  icon and in the sidebar footer. Emoji picker empty-grid behavior without
  `epaint/color_fonts` was observed and fixed by enabling that feature.
