# Spec 256 — Shared tab and field accessibility contracts

## Purpose and evidence

The second review asks to test shared controls through native input and
the accessibility tree. Animated tabs can hide their text, and a field's
clear icon needs a name even when the icon is visually familiar.

## Acceptance criteria

- Given a shared tab, when it is rendered, then it exposes its name and
  selected state. Keyboard activation changes its selection.
- Given a clearable field with content, then its clear action has a
  localized accessible name. Activating it returns focus to the field.
- Given a control with an icon and visible text, then the name remains
  available regardless of icon or clipping.

## Test scenarios

Open the page icon picker through the editor. Inspect the Emoji and Upload
tabs and activate Upload with keyboard input. In the Emoji tab, give the
filter a value, activate its named clear action and check the restored
field focus. Existing Library tests cover disclosure navigation.

## Plan

- [x] Observe the missing shared control semantics.
- [x] Publish tab selection and label the clear action.
- [x] Run the keyboard and accessibility tests and full suite.
