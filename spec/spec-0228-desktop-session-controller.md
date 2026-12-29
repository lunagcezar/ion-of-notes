# Spec 228 - Desktop session controller

The application layer opens the local profile, prepares authenticated
connections, and commits remembered-session changes. The desktop consumes a
typed result and applies its existing view-state transition.

## Acceptance criteria

- Given a readable local profile, when the desktop opens it, then the prepared
  client and catalog refer to the same workspace and the catalog can be saved.
- Given an unreadable profile, then the prepared workspace runs in memory and
  has no path where it could overwrite the unreadable catalog.
- Given pending authentication, then only the accepted connection can save a
  remembered session.

## Verification

Exercise the controller through a local profile with a corrupt catalog,
verify the original bytes, and run the default suite.

The first test failed to compile because the desktop session module did not
exist. The final test exercises the controller used by startup and disconnect.
