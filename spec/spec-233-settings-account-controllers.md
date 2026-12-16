# Spec 233 - Settings and account controllers

Settings owns its dialog and device preferences. The account controller owns
profile requests, profile state, and refresh scheduling. The desktop applies
an account deletion outcome through the existing session transition.

## Acceptance criteria

- Given an account action, then its busy state, completion, and failure are
  managed by the account controller.
- Given a settings page change, then account state is independent of the
  settings dialog's navigation and import state.
- Given an account deletion, then the shell applies the existing disconnect
  and session cleanup.

## Verification

Check the ownership boundary, preserve account UI behavior through the
default test suite, and verify the account transition tests.

The first ownership test failed because settings and its account operation
state were declared inside the desktop frame module.
