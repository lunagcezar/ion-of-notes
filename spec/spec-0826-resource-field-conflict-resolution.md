# Spec 0826: Resource/field-oriented conflict resolution and postcondition

## Purpose and scope

Close R32-05 and its additional resolution risks. Move explicit conflict
resolution into a pure model operation that applies only conflicted page
fields, blocks, page order, entities or deletion state from the chosen source
(local draft or confirmed remote), preserving independent local changes. Verify
the resolution postcondition and structural integrity before clearing
conflicts. Remote deletion removes the page; save-as-copy reidentifies internal
block references.

## Evidence used

- R32 reproduction where choosing remote after a remotely deleted page left the
  page present.
- R32 risks: title resolution replacing whole page, order resolution replacing
  page content, save-as-copy internal references.
- Shared policy from spec 0810 and persistent context from spec 0825.

## Acceptance criteria

- **Given** conflicted title/block plus independent local block edits, **then**
  KeepRemote updates only conflicted values and preserves independent blocks;
  KeepLocal retains all local values.
- **Given** remote page deletion, **then** KeepRemote removes the page and
  KeepLocal preserves the local page.
- **Given** an order conflict, **then** remote resolution applies remote order
  while preserving independent local page content.
- **Given** SaveAsCopy, **then** conflicted page becomes remote while copy has
  fresh page/block/row identities and valid `parent_block` references.
- **Given** resolution cannot satisfy postconditions or integrity, **then**
  conflicts remain and the operation returns false without committing a
  partial draft.

## Test scenarios

- `tests/failure_matrix.rs::conflict_resolution_applies_only_conflicted_fields_blocks_and_entities`
- `tests/failure_matrix.rs::conflict_resolution_preserves_local_content_when_keeping_remote_order_or_deletion`
- `tests/ui.rs::keep_remote_resolution_removes_remotely_deleted_page`
- `tests/ui.rs::save_conflict_copy_reidentifies_internal_block_references`
- Existing conflict autosave/resolution UI test.

## Plan and task list

1. Implement `apply_workspace_conflict_resolution` with field/block/order/
   entity/deletion handling and postcondition verification.
2. Route conventional UI resolution through it, preserving local copies with
   fresh identities and integrity checks.
3. Verify model/UI tests and commit.

## Verification

- Model resolution tests pass for field/block remote and local resolution,
  remote order with independent content, and remote deletion both choices.
- UI deletion test proves remote-deleted page is removed after KeepRemote.
- Save-as-copy test proves fresh block ids and valid internal parent references.
