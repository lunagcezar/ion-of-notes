# Spec 247 — Recover an interrupted workspace transition

## Purpose and evidence

Review finding R-01 and ADR-018 identify a gap between replacing the active
workspace file and publishing the target catalog selection. The departing
workspace may have durable edits that ordinary page writes never copy into
the catalog.

## Acceptance criteria

- Given a durable edit ahead of the catalog, when a process exits after
  writing another workspace and before publishing its selection, then
  reopening restores the latest departing workspace and its selection.
- Given a checkpoint write error, when a transition is requested, then the
  transition reports the error before overwriting the active workspace file.
- Given a completed workspace switch, when switching again or restarting,
  then both workspaces keep their own latest content. Explicit deletion
  still takes effect when the new catalog is published.

## Test scenarios

Run a child integration test process through the public transition and
transport contracts with real JSON adapters. Exit immediately after the
successful replacement response and reopen the files from the parent.
Existing replacement and catalog failure tests cover ordinary rollback.

## Plan

- [x] Observe the restart regression before implementation.
- [x] Checkpoint the authoritative departing workspace and keep it in the
  final catalog when it has not been explicitly removed.
- [x] Verify the full suite and record the guarantee.
