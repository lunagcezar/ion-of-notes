# Spec 398 — Platform capabilities and native integration

## Purpose and evidence

The sixth review (§9.2) recommended a small platform capability boundary so
Android does not copy the desktop implementation or grow ad-hoc native checks.
`src/ui/platform.rs` previously relied only on compile-time cfg branches; the
shared application layer now owns one capability descriptor consulted before
native calls.

## Acceptance criteria

- The platform descriptor lists capabilities for desktop and Android: file
  dialogs, clipboard image/text, external video player, native credential
  store, custom window chrome, keyboard shortcuts, touch input and soft
  keyboard.
- Android explicitly reports desktop-only file, clipboard, external player,
  credential-store and window-chrome capabilities as unavailable and reports
  touch/soft-keyboard as available; desktop reports the inverse for touch and
  supports the desktop capabilities.
- Presentation platform adapters check the capability descriptor before
  invoking native APIs, while compile-time cfg still chooses linked
  dependencies.
- The platform boundary and its Android integration consequences are
  documented for future SAF, clipboard, player and credential integrations.

## Test scenarios (written before implementation)

- `tests/android.rs` — capability matrix, `Platform::current()` and
  `ui/platform.rs` capability-guard assertions in
  `platform_capabilities_separate_desktop_and_android`.

## Design

Extend `src/app/platform.rs` with `Platform`, `PlatformCapabilities` and
`InputProfile`; route `ui/platform.rs` file/clipboard/video entry points through
the capability checks. Document the matrix and "add a capability field and
test, not an ad-hoc cfg branch" rule in architecture and Android docs.

## Plan / tasks

- [x] Add shared platform capability and input descriptors.
- [x] Guard presentation native adapters with capabilities.
- [x] Add the capability matrix regression and documentation.
- [x] Commit the spec.

## Verification

- Green, `cargo test --locked --no-default-features --test android` — 6 passed
  including the expanded capability matrix and adapter guard assertions.
- Runtime native integrations (SAF picker, Android clipboard, external player,
  Keystore) remain unimplemented and are marked unavailable explicitly.
