# Spec 0646 — Isolate MLS page failures during catalog refresh

## Purpose and evidence

R19-03 reproduced that one invalid MLS page aborted the whole catalog refresh:
valid pages disappeared and progress on other pages was lost because the
refresh loop propagated the first error with `?`.

## Scope

Return per-page refresh issues in the sharing catalog, validate/synchronize
each page against a sealed in-memory checkpoint, restore that checkpoint on
failure, and persist progress from pages that did succeed.

## Acceptance criteria

- Given two shared pages where only one has invalid server MLS state, when the
  device refreshes, then the valid page is returned and the invalid page is
  reported as `RecoveryRequired`.
- Given a page whose local device is not in the group, when listed, then the
  issue is `AwaitingEnrollment`; when the member grant is absent then the issue
  is `AccessRemoved`.
- Given valid epoch progress on another page during an isolated refresh, when
  the device checkpoint is reopened, then the valid page's new epoch is durable
  while the failed page retains its previous local epoch.
- Given the desktop editor refreshes, then valid pages remain usable and page
  issues are displayed instead of failing the whole operation.

## Test scenarios

1. New integration test `mls_refresh_isolates_invalid_pages_and_persists_valid_progress`
   grants/rotates two pages, corrupts only page A's server epoch, refreshes and
   verifies page B plus the issue and reopened checkpoint.
2. Existing sharing and editor tests remain green.

## Plan

1. Add `EncryptedPageState` and `SharedPageIssue` to the sharing contract.
2. Extend `SharingCatalog` with page issues.
3. Wrap per-page synchronization in checkpoint rollback and continue.
4. Store valid device progress and surface issues in the editor projection.

## Verification

Red: the test could not observe per-page issues and the old loop aborted on the
first error. Green: the isolated refresh returns page B, reports page A as
`RecoveryRequired`, and reopens durable progress for page B. All 10 tests in
`tests/e2ee_sharing.rs` pass.
