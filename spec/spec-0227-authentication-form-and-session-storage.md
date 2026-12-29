# Spec 227 - Minimize authentication form state and report session file errors

The server form owns editable credentials. Shared rendering state and global
commands carry no password or invitation-token copies. A completed background
connection can save a remembered session only after the current desktop
accepts its result.

## Acceptance criteria

- Given an editable password or invitation token, then it is available only to
  the server form and its submission handler.
- Given malformed remembered-session data, when the desktop loads it, then
  the error is distinguishable from a missing session.
- Given a failed session save or removal, then the active connection state
  and the remembered-session error are independently visible.
- Given a discarded background login, then its result cannot write a token
  to disk.

## Plan and tests

1. Exercise the session file adapter with missing and malformed files and
   check credential redaction in diagnostics.
2. Pass the form buffers only to the settings page that edits them.
3. Apply remembered-session effects on the current desktop session and run the
   default integration suite.

The first regression run failed to compile because the remembered-session
adapter could not report a read error to consumers that need it.
