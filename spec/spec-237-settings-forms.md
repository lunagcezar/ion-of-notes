# Spec 237 - Settings rows and form components

Shared form components own field spacing, settings row sizing, and the
association of visible labels with editable controls. Compact search fields
retain an explicit clear-button option. Credential fields retain masking
and discard undo history.

## Acceptance criteria

- Given a standard server or dictionary field, then its label is associated
  with its input through the shared form component.
- Given a narrow settings pane, then standard form fields fit its width.
- Given a credential edit, then the shared field preserves masking and clears
  the undo buffer.
- Given a search field, then the clear action appears only when enabled.

## Verification

Check the shared form interfaces and run the desktop interaction suite.

The first test failed because the shared form component module did not exist.
