# Spec 0828: Accessible and keyboard conflict resolution

## Purpose and scope

Close R32-06 accessibility/keyboard/Android portion. Expose conventional
workspace conflict state, comparison values and resolution actions in the
AccessKit/TalkBack tree with stable targets, and add keyboard shortcuts for
keep-local, save-copy, remote request, confirm-remote and cancel-remote.

## Evidence used

- R32 UX requirement for keyboard and AccessKit plus Android layout reuse.
- Existing encrypted conflict accessibility pattern from specs 0738/0680.

## Acceptance criteria

- **Given** a conventional conflict, **then** the accessibility tree contains
  named heading, comparison, keep-local, save-copy and remote buttons.
- **Given** a prompted remote resolution, **then** confirm/cancel are
  accessible and cancel preserves the local draft.
- **Given** comparison enabled, **then** accessible preview exposes local and
  remote values.
- **Given** keyboard input, **then** Ctrl+Shift+L/R/S and confirm-remote
  Ctrl+Shift+Enter or Escape cancel drive the same resolution flow.

## Test scenarios

- `tests/accessibility.rs::accessibility_conflict_flow_compares_and_confirms_remote_resolution`
- `tests/accessibility.rs::accessibility_conflict_cancel_preserves_draft`
- `tests/ui.rs::conflict_panel_keyboard_shortcuts_control_resolution`

## Plan and task list

1. Add conventional conflict targets/tree projection and action dispatch.
2. Share conflict value formatting with UI panel.
3. Add keyboard shortcut collector and UI/accessibility tests.

## Verification

- Accessibility suite 10 passed including compare/confirm and cancel flows
  with named interactive nodes.
- UI keyboard regression passed: Escape cancels prompt, Ctrl+Shift+Enter
  confirms remote resolution.
