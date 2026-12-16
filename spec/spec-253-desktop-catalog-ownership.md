# Spec 253 — Own the local catalog in the desktop session layer

## Purpose and evidence

Review findings R-07 and R-09 identify direct store access in the desktop
shell and the catalog path being carried beside presentation state.

## Acceptance criteria

- Given a local catalog and a new active snapshot, when saving it, then
  the desktop session layer persists and publishes the same selection.
- Given a write failure, then the catalog retains its previous published
  state and the application receives the storage error.
- Given a workspace transition, then the session layer checks local
  durability and owns the checkpoint, replacement and catalog publication
  protocol already defined by specs 225 and 247.

## Test scenarios

Exercise the public desktop catalog interface with real temporary files
and a blocked output path. Keep the restart and interrupted transition
integration tests through the existing application entry points.

## Plan

- [x] Observe the missing catalog ownership interface.
- [x] Move the catalog path, publication and transition into the session layer.
- [x] Preserve compatibility for existing bootstrap callers and run tests.
