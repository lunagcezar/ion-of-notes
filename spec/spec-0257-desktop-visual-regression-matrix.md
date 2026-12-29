# Spec 257 — Exercise a desktop visual regression matrix

## Purpose and evidence

The second review requests repeatable coverage across viewports, locales,
themes and application states. The existing screenshots and headless
desktop tests define the application's own layout references.

## Acceptance criteria

- Given compact, normal or wide logical dimensions, then the production
  header keeps its localized Share action fully inside the visible clip
  under both themes and the tested DPI scales.
- Given the opt-in native matrix on a graphical host, then the built app
  captures nonblank PNGs through the shipped screenshot entry point using
  isolated fixture profiles and multiple application states.

## Test scenarios

Drive the production desktop through synthetic eframe frames for layout
checks. The opt-in screenshot suite runs the actual desktop binary and
requires an available display and renderer. Neither test uses a proprietary
UI image as a golden comparison.

## Plan

- [x] Add and exercise the layout matrix.
- [x] Add and exercise native capture on the available host.
- [x] Record which states the two gates cover.
