# Spec 0698: Revision-safe MLS pending save reconciliation

## Purpose and scope

Close R21-02: recovering an earlier acknowledged MLS save adopted the current
server revision as the base for a newer local draft. If a peer had confirmed an
intermediate revision, the local draft silently overwrote that peer's work.
Track the acknowledged receipt revision separately from the current server
revision, reject drafts based on an older revision with a typed conflict, and
map that conflict into the encrypted editor's existing conflict-resolution UI.

## Evidence used

- R21-02 reproduction: editor save A confirmed as revision 3 with a lost
  acknowledgement, owner saved B as revision 4, and the editor's draft C was
  persisted as revision 5 overwriting B.
- Specs 0682/0687 pending-save recovery and encrypted editor conflict UI.

## Acceptance criteria

- **Given** an editor save confirmed at revision 3 with a lost acknowledgement
  and a peer save at revision 4, **when** the editor saves a draft based on
  revision 2 or 3, **then** the save fails with `MlsSaveConflict`, revision 4
  remains persisted, and the peer's content is not overwritten.
- **Given** the same lost acknowledgement with no intervening peer revision,
  **when** the editor saves a newer draft, **then** it still persists as the
  next revision after the acknowledged save.
- **Given** the encrypted editor receives `MlsSaveConflict`, **then** it enters
  the existing conflict state and keeps the local draft available for compare,
  save-as-new-page, or reload.

## Test scenarios

- `tests/e2ee_sharing.rs`:
  - `mls_recovery_rejects_saving_over_a_peer_confirmed_revision`
  - existing `mls_save_reconciles_lost_confirmation_*` and
    `mls_refresh_reconciles_pending_save_after_credentials_reopen`

## Plan and task list

1. Add the red two-participant lost-acknowledgement/peer-save test.
2. Compare the acknowledged receipt revision with the current server revision
   during pending-save reconciliation and return `MlsSaveConflict` for unknown
   intermediate revisions.
3. Map `MlsSaveConflict` to the encrypted editor conflict state.
4. Run the E2EE sharing suite and update docs, changelog and the spec index.

## Verification

- Red: the new test observed revision 5 with the local draft overwriting
  `peer confirmed`.
- Green: the test passes, the existing lost-confirmation tests pass, and the
  server remains at revision 4 with `peer confirmed`.
