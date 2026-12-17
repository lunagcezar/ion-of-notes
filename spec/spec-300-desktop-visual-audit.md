# Spec 300 — Desktop visual audit

## Purpose

Audit the desktop controls identified in the fifth review. Capture the native
matrix and inspect local layouts, then check fidelity against the reference
sets when they are available.

## Acceptance criteria

- Given the current desktop build, when the native matrix runs, then seven
  surfaces render and the headless matrix verifies interaction and layout.
- Given Portuguese or Esperanto settings, when People shows the Members tab,
  then the role column and role caption appear in the selected language.
- Given access to all 170 documented reference captures, when the audit runs,
  then it can compare the app with the complete evidence inventory.

## Tests and plan

1. Inspect the native screenshots and record which comparisons are possible.
2. Extend the headless visual matrix with the People role regression found in
   the Portuguese capture. Reuse the existing app and accessibility fixture.
3. Localize role captions and headers through the existing catalog and capture
   the native matrix again after the correction.

The `reference/`, `screenshots/` and `app/screenshots/` directories were
absent from this checkout. The native matrix can verify the application
surfaces. The complete reference comparison is pending access to those sets.

The Portuguese role heading failed the new assertion before the fix. The
headless interaction matrix, the seven native captures and the full suite
passed after translation. The updated Portuguese screenshot shows the role
heading and owner caption in the selected language.
