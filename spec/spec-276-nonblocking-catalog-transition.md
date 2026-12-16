# Spec 276 — Change local workspaces without blocking desktop frames

## Purpose

Selecting a local workspace synchronously drained the writer and wrote the
catalog checkpoint, target snapshot and final selection from the UI
thread. Create, rename and delete use the same catalog transaction.

## Acceptance criteria

- Given a pending source edit, when a different workspace is selected,
  then the desktop submits that edit before beginning the transition.
- Given a held target write, then the window remains responsive and the
  catalog still selects the departing workspace.
- Given a successful transition, then the desktop installs the target only
  after publication. Given a rejected transition, then it keeps the
  previous workspace and shows the error. A failed rollback leaves the
  departing document available in temporary recovery mode.
- Given a close request during the transaction, then close waits for
  acknowledgment before releasing the original storage handles.

## Tests and plan

Use the normal desktop workspace selection command with a controlled store.
Run success and rejection with the target held, and check the displayed
workspace and catalog. Reuse the existing restart tests for checkpoints
and the viewport tests for pending save feedback. Run the default suite.

The original transition blocked the frame while the target write was held.
The new path kept frames available, flushed the departing edit first and
retained the old selection during the target write. Tests also exercised a
rejected target and a rejected rollback after catalog publication failed.
The default Cargo suite passed.
