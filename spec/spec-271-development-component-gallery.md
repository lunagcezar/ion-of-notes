# Spec 271 — Development-only desktop component gallery

## Purpose and evidence

The third review recommended an interactive gallery of the existing
desktop controls. The guidelines in `docs/ui-guidelines.md` identify the
shared presentation components and their layout tokens.

## Acceptance criteria

- Given a development build with the gallery enabled, then buttons,
  navigation, tabs, forms, dialogs, popovers and status examples are
  available through the existing widgets.
- Given mouse or keyboard interaction, then the examples show normal
  hover, press, focus, selection and disabled behavior.
- Given a release build or a regular production launch, then the gallery
  is unavailable. Opening the debug gallery uses an isolated workspace.

## Test scenarios

Render the gallery through a headless app frame. Verify an accessible
open action, disabled control and modal dismissal. Reuse the existing
native screenshot entry point for optional visible captures.

## Plan

- [x] Observe the missing component gallery entry point.
- [x] Wire production widgets into the gated development surface.
- [x] Document the gallery and run the full suite.

The headless regression first failed to compile because there was no
gallery entry point. It then verified the disabled state and modal
controls in the rendered accessibility tree. The full Cargo suite passed.
