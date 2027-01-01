# Spec 0777: Three-way page, field and entity confirmation reconciliation

## Purpose and scope

Close R30-02. Confirmation reconciliation now performs a three-way merge
(`base`, `local`, `confirmed`) instead of replacing an entire changed page or
collection with local content. Independent same-page field changes, block
identities, properties, rows and workspace collections merge safely; true
same-field divergence is reported through `ReconciliationResult::Conflict`
while preserving the local draft in the legacy helper.

## Evidence used

- R30-02: base title `Home`/favorite false; local changed favorite true; peer
  confirmed title; previous reconciliation replaced the whole page with local
  content and then attached the confirmed revision/digest, losing peer title.

## Acceptance criteria

- **Given** local and confirmed changes on different fields of the same page,
  **then** both changes are merged with confirmed revision/digest.
- **Given** independent block edits/additions on the same page, **then** both
  sets are preserved by block id.
- **Given** both sides change the same field differently, **then** a
  `WorkspaceConflict` identifies resource/field and the result is `Conflict`
  with the local draft available.
- **Given** independent workspace comment/database/data-source/view/upload/asset
  changes, **then** entity-id merging preserves both sides.

## Test scenarios

- `tests/failure_matrix.rs`: `three_way_confirmation_merges_independent_same_page_changes`
- Existing `confirmation_reconciliation_preserves_peer_and_local_changes` and
  confirmation reconciliation matrix tests.

## Plan and task list

1. Add the red same-page title/favorite/block regression plus conflict check.
2. Implement field/block/entity three-way merge and explicit conflict result.
3. Run failure-matrix/model/remote tests and update docs.

## Verification

- Green: same-page title/favorite and independent block changes merge, and
  same-field divergence reports `page.p-home/title` conflict.
