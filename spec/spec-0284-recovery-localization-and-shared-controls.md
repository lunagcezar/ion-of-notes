# Spec 284 — Localize recovery operations and share recovery controls

## Purpose and evidence

Review finding R4-09 identified hard-coded English messages in recent import
and workspace-operation flows and in the delayed/stopped recovery views.
Section 8.3 identified basic `ui.button` controls in the recovery screens
instead of the shared widget components.

## Acceptance criteria

- Given recent import, workspace-operation and recovery messages, then
  dynamic values use named translation keys and counted import copy selects a
  singular or plural key in all three locales.
- Given every desktop `ui_text` literal in `src/ui`, then a matching key
  exists in the English, Portuguese and Esperanto catalogs, enforced by a
  test.
- Given a recovery, delayed-operation or failure screen, then it renders with
  the shared palette surface and `action_button` controls with consistent
  button styles.

## Test scenarios

Expand `tests/i18n.rs` to scan desktop UI literals for catalog keys and to
exercise counted and parameterized dynamic messages in every locale. Re-run
the delayed-operation, stopped-worker, temporary-workspace and structural
close desktop regressions.

## Plan

- [x] Observe untranslated dynamic and recovery copy and basic recovery buttons.
- [x] Add plural/parameter helpers and catalog keys in all locales.
- [x] Render recovery screens with shared surfaces and action buttons.
- [x] Run the i18n and desktop recovery regressions and full suite.

The locale-coverage regression first failed because the new recovery and
operation copy lacked explicit keys. With all three catalogs updated and the
shared controls wired, the i18n and recovery tests passed. The default Cargo
suite passed.
