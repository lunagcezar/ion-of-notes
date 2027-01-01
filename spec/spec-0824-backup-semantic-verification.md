# Spec 0824: Semantic verification before backup publication

## Purpose and scope

Close R32-03/R32 recommendation that a backup which would fail semantic
verification must fail during generation with a diagnostic instead of being
published. Factor shared digest and `WorkspaceIntegrity` checks and apply them
to the staged backup database before upload copy/manifest publication, keeping
restore semantic checks as the second line of defense.

## Evidence used

- R32 finding that a backup produced from an inconsistent workspace was
  accepted and only rejected later during restore.
- Shared validator from spec 0823 and restore verification from spec 0814.

## Acceptance criteria

- **Given** an invalid workspace hierarchy or digest mismatch, **then**
  `backup_workspace` returns `IntegrityMismatch` in `Verification` and does not
  publish the destination bundle.
- **Given** a valid workspace, **then** backup still succeeds and restore
  validates digest, structural integrity and uploads.
- **Given** a tampered bundle whose database passes manifest checks, **then**
  restore still rejects semantic corruption before publishing destination.

## Test scenarios

- `tests/release.rs::backup_rejects_semantically_inconsistent_workspace_before_publication`
- `tests/release.rs::restore_rejects_semantically_inconsistent_workspace_bundle`

## Plan and task list

1. Extract shared entity semantic verification helper in bundle module.
2. Validate staged backup database before uploads/manifest publication.
3. Update restore test to tamper a validly published bundle and verify both
   backup and restore diagnostics.

## Verification

- Red: backup returned `Ok(())` for an active page under a trashed parent.
- Green: backup rejects before publication with `trashed parent` detail and no
  destination; restore semantic digest rejection still passes.
