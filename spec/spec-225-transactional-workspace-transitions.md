# Spec 225 - Transactional workspace transitions

The desktop commits workspace selection and content together from the user's
perspective. The application replaces the local server workspace before
publishing the new selection to the catalog and editor. Catalog failure
causes an attempt to restore the previously active server workspace.

## Acceptance criteria

- Given a failed replacement, when the user switches workspace, then the current
  editor and catalog selection remain active.
- Given a server success followed by catalog failure, when the user switches
  workspace, then the previous server content is restored and the failure is
  surfaced.
- Given unsaved edits, when the application cannot submit them, then a
  workspace transition leaves the editor open.
- Given a successful transition, then the editor displays the acknowledged
  workspace and clears its scoped navigation.

## Plan and tests

1. Exercise failed replacement through the workspace client and the snapshot
   store seam.
2. Exercise catalog failure after a successful server replacement.
3. Route desktop workspace commands through the shared transition operation.

The first test failed to compile because there was no application operation
that could change the server and catalog together. The catalog failure test
blocks the output path with an ordinary file and checks both the server and
the saved workspace after compensation.
