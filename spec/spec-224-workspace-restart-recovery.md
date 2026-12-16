# Spec 224 - Recover workspace content at desktop startup

The desktop catalog selects the workspace. Its cached active snapshot may
lag the workspace document after a successful server write and an interrupted
catalog save. Startup reconciles snapshots using workspace identity and version.

## Acceptance criteria

- Given a catalog snapshot and a newer durable document for the same workspace,
  when the desktop starts, then both the catalog view and server use the durable
  document.
- Given different workspace identities, when the desktop starts, then it keeps
  the catalog selection and does not replace another workspace's content.
- Given unreadable data, startup fails closed and preserves the existing bytes.

## Plan and tests

1. Commit an edit through the local client while leaving an older catalog.
2. Reopen the desktop and inspect the page through the same client contract.
3. Test corrupt snapshots with a valid catalog and preserve legacy selection.

The restart test drops the first client and reopens the actual JSON files
through the production composition root.

Before the change the restart test reopened the original title even though the
local client had successfully committed the edit to the workspace file.
