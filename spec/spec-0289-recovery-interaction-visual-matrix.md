# Spec 289 — Expand the visual matrix to recovery and interaction flows

## Purpose and evidence

Review finding R4-11 identified that the visual matrix mostly exercised
independent surfaces. It lacked component-interaction checks for overlays,
escape focus restoration, resize/locale changes, save failures, deep tree
expansion and scale changes.

## Acceptance criteria

- Given a page-menu popover over the editor, when the viewport shrinks, then
  the popover stays inside the viewport; when Escape closes it, focus returns
  to its trigger.
- Given the Settings dialog open, when the language changes, then the
  localized surface remains visible inside the resized viewport.
- Given a save failure, then the document title and sidebar remain visible
  and the retry action stays accessible.
- Given a deep page tree, when nested nodes are expanded at normal and
  increased scale, then rows stay aligned and clipped within the sidebar.

## Test scenarios

Add interaction regressions to `tests/visual_matrix.rs` using the production
headless desktop frame, AccessKit actions and geometry assertions. These
tests stay in the default desktop suite; native captures remain optional.

## Plan

- [x] Observe missing overlay, focus, failure and deep-tree interaction cases.
- [x] Add Escape close and trigger focus restoration to page actions.
- [x] Cover resize, locale change, save failure and deep tree scale in the matrix.
- [x] Run the visual matrix and full suite.

The Escape-focus regression first failed because the page-actions window did
not handle Escape or restore trigger focus. With Escape handling and focus
restoration, all interaction scenarios passed in the default suite.

The default Cargo suite passed.
