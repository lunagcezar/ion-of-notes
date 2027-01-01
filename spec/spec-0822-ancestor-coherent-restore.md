# Spec 0822: Coherent subtree restore with trashed ancestors

## Purpose and scope

Close R32-03. Restoring a page that remains under a trashed ancestor now
automatically restores every required trashed ancestor, while sibling
subtrees remain trashed. Recomposed `ChildPage` markers keep the tree
coherent so every produced backup remains restorable.

## Evidence used

- R32 reproduction: trash parent, restore only child, backup succeeds but
  restore rejects `restored active page has a trashed parent`.
- Existing restore marker recomposition from spec 0783.

## Acceptance criteria

- **Given** a trashed parent with several children, **then** restoring one
  child restores the required ancestor chain and that child's subtree.
- **Given** sibling subtrees still in the trash, **then** they remain trashed.
- **Given** the restored tree, **then** every active page has active ancestors
  and parent `ChildPage` markers are recomposed idempotently.

## Test scenarios

- `tests/model.rs::restoring_a_descendant_restores_required_ancestors_without_siblings`
- Existing restore marker idempotence tests.

## Plan and task list

1. Extend `Workspace::restore_page` to include trashed ancestors and return
   all restored ids.
2. Preserve sibling trash state and marker recomposition.
3. Verify red/green tree invariants and commit.

## Verification

- Red regression: restore returned only the child and left parent trashed.
- Green: ancestor and child subtree active, sibling trashed, markers restored
  and no active page has a trashed parent.
