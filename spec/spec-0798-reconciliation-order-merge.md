# Spec 0798: Three-way reconciliation of page, block and collection order

## Purpose and scope

Close R31-04. Reconciliation now merges ordered collections and page/block
lists three ways instead of prefixing base/local order. If only the confirmed
side reordered, its order is adopted; if only the local side reordered, local
order survives; independent insertions are anchored near their neighbours;
items are ordered only after the merged item map determines survivors; and
incompatible reorders of base items report an `order` conflict while keeping
the local draft. The identity property `merge(base, base, confirmed) ==
confirmed` holds for unchanged local state.

## Evidence used

- R31-04: remote-only page reorder was undone by reconciliation; a remote block
  inserted at the beginning lost its position when local favourite changed;
  both came from `base_order.iter().chain(local_order).chain(confirmed)` order
  construction in `crates/ion-model/src/diff.rs`.
- `ConfirmationController` and existing three-way merge tests.

## Acceptance criteria

- **Given** base and local have the same order and confirmed reorders, **then**
  reconciliation adopts the confirmed order without conflicts or local diff.
- **Given** local changes a page field and confirmed inserts a block at the
  start, **then** both changes merge and the inserted block stays first.
- **Given** incompatible local/confirmed reorders of base items, **then** a
  conflict with field `order` is reported and local order is retained.
- **Given** deleted/merged items, **then** result ordering only includes merged
  survivors and has no duplicates.
- **Given** unchanged local workspace and any confirmed snapshot, **then**
  `reconcile(base, base, confirmed) == confirmed`.

## Test scenarios

- `tests/failure_matrix.rs`:
  `confirmation_reconciliation_preserves_remote_order_and_insertions`
- Existing three-way confirmation/controller regressions and release conflict
  benchmark.

## Plan and task list

1. Add order-merging regression covering remote reorder, remote block insertion,
   identity property and conflicting reorders.
2. Implement shared `merge_order` for pages, blocks and id-keyed collections;
   compute merged item maps before ordering and report structural order conflict.
3. Run model/failure-matrix benchtests and commit docs.

## Verification

- Green: remote-only reorder matches confirmed; local favourite + remote block
  at index 0 both survive with block first; `merge(base, base, confirmed)`
  equals confirmed; incompatible reorder reports `order` conflict with local
  draft.
