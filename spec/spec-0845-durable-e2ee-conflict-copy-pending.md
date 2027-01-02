# Spec 0845: Preserve encrypted conflict draft until copy persistence confirms

## Purpose and scope

Close R33-03. Introduce a durable encrypted pending-copy recovery record for
"save draft as new page": retain the original encrypted conflict draft and
publish the copy only after the durable copy confirmation; remove recovery
records only after confirmation of persisted copy revision.

## Evidence used

- R33 reproduction with SQLite: after Save draft as new page, the copy existed
  only in RAM while original conflict draft blob was already deleted.
- Existing encrypted conflict draft storage from spec 0829.

## Acceptance criteria

- **Given** SaveAsCopy clicked, **then** a pending-copy encrypted record and
  original draft remain in private storage until copy page is durably saved.
- **Given** durable copy confirmation, **then** pending-copy index and original
  conflict draft are removed.
- **Given** pending copy record, **then** original page conflict draft is not
  prematurely deleted by frame persistence cleanup.

## Test scenarios

- `tests/remote.rs::encrypted_editor_resolves_conflicts_by_reloading_or_saving_a_new_page`
  extended to assert pending record + original draft exist before copy save and
  are removed after confirmed copy.

## Plan and task list

1. Add encrypted pending conflict copy store/load/list/delete APIs with index.
2. Track pending copies in E2EE editor; include original draft in persisted
   draft set and confirm cleanup only after copy revision is durable.
3. Extend remote conflict test and commit.

## Verification

- Extended remote conflict regression passed: pending copy indexed and original
  encrypted draft retained before persistence; after durable copy save both
  pending index and original draft were cleared and two pages remained.
