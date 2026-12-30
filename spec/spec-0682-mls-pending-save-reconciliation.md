# Spec 0682: Reconcile MLS pending saves without discarding newer drafts

## Purpose and scope

Close R20-02 and R20-03. A lost MLS save acknowledgement left a pending save
whose identity matched only page/revision/epoch, so a newer draft could be
reported as saved while the older content was persisted. After reopening
credentials, the stale pending save also blocked all future saves.

## Evidence used

- R20-02 reproduction: lost acknowledgement on revision 2, then title changed
  to `newer draft`; `save` returned success while storage kept the older title.
- R20-03 reproduction with `FileCredentialStore` and SQLite: refresh after
  reopen loaded revision 3 but the next save failed with
  `another MLS page save is awaiting confirmation`.

## Acceptance criteria

- **Given** a pending save for the same page/revision/epoch with different
  content, **when** a new draft is saved, **then** the old pending operation is
  reconciled first and the new draft is saved as the next revision.
- **Given** the exact same draft is retried, **then** the pending signed
  request is replayed without creating another revision.
- **Given** credentials are reopened while a pending save exists and the
  server accepted it, **when** the catalog refreshes, **then** the pending save
  is reconciled before editing and the next save succeeds.
- **Given** a reopened page already has the same content as the reconciled
  pending save, **then** it returns the accepted revision without duplicating
  the write.

## Test scenarios

- `tests/e2ee_sharing.rs`:
  - `mls_save_reconciles_lost_confirmation_with_the_same_request`
  - `mls_save_reconciles_lost_confirmation_then_preserves_newer_draft`
  - `mls_refresh_reconciles_pending_save_after_credentials_reopen`

## Verification

- `cargo test --test e2ee_sharing`
