# Spec 0699: Consistent catalog after pending save recovery

## Purpose and scope

Close R21-03: a catalog refresh reconciled a pending MLS save after listing
shared pages, then built the returned catalog from the stale pre-recovery page
list. Re-fetch shared pages after any pending-save reconciliation, mark
snapshot/delta-bound catalogs as stale when recovery happened after their
cursor was read, and reload a fresh snapshot so revision, content and cursor
describe the same logical state.

## Evidence used

- R21-03 reproduction: pending save recovered revision 3 while `refresh()`
  returned revision 2.
- Spec 0683 atomic catalog snapshot and spec 0698 revision-safe recovery.

## Acceptance criteria

- **Given** a pending MLS save that failed before reaching the server, **when**
  `refresh()` reconciles it, **then** the returned catalog contains the
  recovered revision and decrypted content.
- **Given** a full snapshot or incremental delta whose cursor was read before
  pending-save reconciliation, **then** `SharingCatalog.catalog_stale` is set
  and the encrypted editor reloads a fresh catalog before accepting the cursor.
- **Given** a pending save that cannot be reconciled, **then** its recovery
  issue is returned and the rest of the catalog remains available.

## Test scenarios

- `tests/e2ee_sharing.rs`:
  `mls_refresh_returns_the_recovered_revision_after_pending_save`
- `tests/remote.rs`: existing encrypted editor refresh/conflict tests.

## Plan and task list

1. Add the red refresh-after-pending-save revision test.
2. Track pending-save reconciliation in `refresh_catalog`, re-fetch shared
   pages, and expose `catalog_stale` for cursor-bound callers.
3. Reload the full catalog in the encrypted editor when a snapshot/delta was
   invalidated by pending-save recovery.
4. Run E2EE and remote editor tests; update docs, changelog and spec index.

## Verification

- Red: returned catalog revision `2` while the server held revision `3`.
- Green: the new test returns revision `3` and recovered content; existing
  encrypted editor refresh and conflict tests pass.
