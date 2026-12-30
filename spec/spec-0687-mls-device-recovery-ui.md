# Spec 0687: MLS delayed device recovery actions in the desktop UI

## Purpose and scope

Close R20-09. `SharingSession::recover_device` existed and was tested but the
desktop encrypted editor only displayed issue text, leaving no product action
for a stale device or an authorized full-access device to complete recovery.

## Evidence used

- R20-09 inspection: `src/ui/e2ee/editor/view.rs` showed issues as labels only.
- Existing core recovery flow in `src/e2ee/sharing/session.rs` and
  `tests/e2ee_sharing.rs`.

## Acceptance criteria

- **Given** an `AwaitingEnrollment` issue on the stale device, **then** the
  editor offers **Request recovery** and publishes a fresh KeyPackage through
  the existing enable flow, then refreshes.
- **Given** a full-access device with a stale group device in the access
  panel, **then** it lists the stale device and offers **Recover device**,
  which runs `recover_device`, updates the entry content/revision/epoch,
  clears the page issue and triggers refresh.
- **Given** recovery succeeds, **then** the reopened page content matches the
  updated shared page.

## Test scenarios

- `tests/e2ee_sharing.rs`:
  - `mls_history_retention_marks_stale_device_for_recovery_and_readmits_it`
    (uses `recover_device_page` and verifies reopened content).
- `tests/i18n.rs`: locale keys for recovery actions remain complete.

## Verification

- `cargo test --test e2ee_sharing mls_history_retention`
- `cargo test --no-default-features --test i18n`
