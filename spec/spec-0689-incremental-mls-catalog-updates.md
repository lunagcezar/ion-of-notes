# Spec 0689: Incremental MLS catalog updates

## Purpose and scope

Close R20-10. The encrypted editor treated any `mls_pages` entry in an
incremental catalog delta as a reason to reload the entire encrypted catalog.
This spec processes only the changed MLS pages while reserving full reloads
for reset-required deltas or missing shared access.

## Evidence used

- R20-10 inspection: `src/ui/e2ee/editor.rs` returned `load_full_catalog` when
  `delta.mls_pages` was non-empty.
- Existing incremental catalog contract in `src/e2ee/catalog.rs`.

## Acceptance criteria

- **Given** an incremental delta containing changed MLS shared pages and
  shared access is enabled, **then** the editor refreshes only those shared
  pages, decrypts changed private pages if present, merges entries, updates
  issues/members/devices, and does not list/decrypt the full shared catalog.
- **Given** a reset-required delta or changed MLS pages without shared access,
  **then** the editor falls back to the consistent full snapshot.
- **Given** removed pages, **then** they are removed from the editor projection
  and stale issues are cleared.

## Test scenarios

- `tests/e2ee_sharing.rs`:
  - `mls_history_retention_marks_stale_device_for_recovery_and_readmits_it`
    verifies `refresh_changed` opens a changed MLS page without requesting
    `/api/v2/e2ee/mls/pages`.
- `tests/remote.rs`: existing incremental catalog test remains green.

## Verification

- `cargo test --test e2ee_sharing mls_history_retention`
- `cargo test --test remote encrypted_editor_scheduled_refresh_uses_incremental_catalog`
