# Spec 0840: Reject structural field changes through conventional page PATCH

## Purpose and scope

Close R33-01 reproduction C. Conventional page PATCH validates the proposed
page against shared integrity invariants and rejects parent or trash-state
changes; those structural transitions belong to move/trash/restore commands.

## Evidence used

- R33 reproduction C: PATCH changing `parent` to a missing page returned
  success and produced an invalid hierarchy rejected by backup/SQLite verify.
- R33 architectural recommendation to separate editable fields from structural
  fields.

## Acceptance criteria

- **Given** a page PATCH changing `parent` (active or missing) or `trashed`,
  **then** validation rejects it and workspace/page revision remain unchanged.
- **Given** a normal content PATCH, **then** title/content/favorite/etc still
  updates and preserves structural fields.
- **Given** a proposed page with invalid parent/trash/markers, **then**
  `WorkspaceIntegrity::validate_page_candidate` rejects before mutation.

## Test scenarios

- `tests/client.rs::conventional_patch_rejects_structural_fields_without_mutation`
- Existing page PATCH/revision suites and backup integrity suites.

## Plan and task list

1. Add shared `validate_page_candidate` integrity check.
2. Reject parent/trash PATCH changes before mutation in update_page.
3. Verify red/green and commit.

## Verification

- Red test failed because PATCH changed parent to `p-start`.
- Green test passed: parent/trash/missing-parent PATCH rejected with unchanged
  workspace/revision, while title PATCH succeeds.
