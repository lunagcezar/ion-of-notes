# Spec 275 — Import workspace content without blocking desktop frames

## Purpose

The direct import path parsed files on a worker but sent the import request
and wrote the local catalog on the desktop thread.

## Acceptance criteria

- Given an import whose workspace write is held, when a desktop frame runs,
  then it can show progress without waiting for storage.
- Given a successful write, then the new pages enter the editor and the
  local catalog after the request is acknowledged.
- Given a rejected write, then the current workspace remains open and the
  import reports the error without publishing the rejected pages.
- Given a close request after submission, then the desktop waits for the
  operation's result before allowing the window to close.

## Tests and plan

Use the normal desktop file path entry point with a file and a gated
workspace store. Verify a returned frame, absence of premature catalog
publication and the saved page after release. Run the default suite and
reuse the HTTP and SQLite import contracts.

The regression first failed to compile because the file-path import had no
desktop entry point. With the workspace writer held, the test observed a
progress frame and a deferred close. Releasing storage let the import
publish its catalog entry before closing. The default Cargo suite passed.
