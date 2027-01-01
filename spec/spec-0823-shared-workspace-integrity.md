# Spec 0823: Shared workspace structural integrity validator

## Purpose and scope

Add `WorkspaceIntegrity::validate` in `ion-model` as the shared entity-level
invariant checker for page identity, parent references, cycles, active pages
under trashed parents and `ChildPage` markers. Use it on workspace replacement,
import, desktop snapshot submission and restore semantic verification.

## Evidence used

- R32 recommendation for one shared `WorkspaceIntegrity` validator reused by
  mutation, persistence, backup and restore.
- Existing duplicated hierarchy checks in backup/restore and server use cases.

## Acceptance criteria

- **Given** a coherent hierarchy, **then** validation succeeds.
- **Given** duplicate/empty page IDs, missing parents, parent cycles, active
  children of trashed parents or markers to missing pages, **then** validation
  fails with a specific error.
- **Given** workspace replacement or snapshot submission with inconsistent
  hierarchy, **then** the server rejects it without mutation.
- **Given** restore verification, **then** it uses the shared validator in
  addition to digest and upload checks.

## Test scenarios

- `tests/model.rs::shared_integrity_validator_rejects_trashed_parents_cycles_and_missing_markers`
- `tests/model.rs::shared_integrity_validator_rejects_duplicate_page_ids`
- `tests/client.rs::workspace_replace_rejects_semantically_inconsistent_hierarchy`

## Plan and task list

1. Add `WorkspaceIntegrity` and `WorkspaceIntegrityError` to `ion-model`.
2. Wire into replacement, snapshot submission, import and restore checks.
3. Verify red/green invariants and commit.

## Verification

- Red: tests failed to compile before the validator existed.
- Green: validator tests and replacement rejection pass; existing restore
  semantic tests remain green after switching to the shared validator.
