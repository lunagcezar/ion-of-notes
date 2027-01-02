# Spec 0848: Normalize successive conflicts and superseding remote deletions

## Purpose and scope

Close R33-05. Conflict accumulation normalizes superseded transitions per
resource: remote page/block deletion replaces prior field/block conflicts for
that resource, repeated field conflicts replace themselves, and unrelated
unresolved conflicts remain. KeepRemote resolution succeeds after title
conflict followed by remote page deletion.

## Evidence used

- R33 reproduction: title conflict persisted and remote deletion appended a
  second conflict; resolver returned false ("cannot accept remote deletion").
- Persistent conflict state from spec 0825 and resolver from spec 0826.

## Acceptance criteria

- **Given** title conflict then remote page deletion, **then** active conflict
  list contains deletion instead of title, and KeepRemote removes page.
- **Given** repeated field conflict or block deletion, **then** same field/
  block conflict is replaced without duplicates.
- **Given** unrelated resource conflict, **then** it remains unresolved.

## Test scenarios

- `tests/failure_matrix.rs::successive_remote_deletion_normalizes_prior_page_field_conflicts`
- `tests/ui.rs::title_conflict_followed_by_remote_deletion_resolves_keep_remote`

## Plan and task list

1. Add conflict update normalization in `ConfirmationController`.
2. Verify model normalization/resolution and UI sequence; commit.

## Verification

- Red model regression failed with both `[title, deleted]` conflicts.
- Green model and UI tests passed: deletion superseded title, KeepRemote
  removed page and cleared conflict list.
