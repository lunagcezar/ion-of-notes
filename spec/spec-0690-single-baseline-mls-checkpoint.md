# Spec 0690: Reduce MLS refresh checkpoint cost with one baseline checkpoint

## Purpose and scope

Close R20-11. `SharingSession::refresh` sealed a complete device checkpoint
before every shared page to isolate failures, giving O(pages × device state)
checkpoint work. Keep failure isolation while taking one baseline checkpoint
per refresh and replaying already-applied pages after restoring it.

## Evidence used

- R20-11 inspection: per-page `device.seal_checkpoint()` inside the refresh
  loop in `src/e2ee/sharing/session.rs`.
- Existing failure-isolation regression
  `mls_refresh_isolates_invalid_pages_and_persists_valid_progress`.

## Acceptance criteria

- **Given** a refresh over many shared pages, **then** only one baseline
  checkpoint is sealed in the normal path.
- **Given** an invalid page after valid pages, **then** the device is restored
  to the baseline and valid pages are replayed, preserving their progress while
  the invalid page is reported as `RecoveryRequired`.
- **Given** valid pages after the invalid page, **then** they continue to open
  and persist.

## Test scenarios

- `tests/e2ee_sharing.rs`:
  - `mls_refresh_isolates_invalid_pages_and_persists_valid_progress` now
    includes a valid page processed before the invalid page and verifies both
    valid pages remain available with persisted epoch progress.

## Verification

- `cargo test --test e2ee_sharing mls_refresh_isolates`
