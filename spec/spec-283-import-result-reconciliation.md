# Spec 283 — Reconcile acknowledged imports with the local projection

## Purpose and evidence

Review finding 7.2 identified that import completion ignored errors from
adding acknowledged pages to the local workspace and committed baseline. A
local inconsistency could diverge the visible workspace from the result
reported to the user and accepted by the server.

## Acceptance criteria

- Given an acknowledged import, then all pages are applied atomically to
  the local workspace and committed baseline; a partial batch is never kept.
- Given a local application failure, then the desktop requests the
  authoritative workspace snapshot, rebuilds the local projection and keeps
  the status consistent with the acknowledged server result.
- Given a failed reconciliation snapshot, then the status reports that the
  imported pages were saved but the local view still needs reloading and
  requests a pending reload.

## Test scenarios

Simulate a stale local workspace missing an imported parent while the server
holds the acknowledged hierarchy, apply the acknowledged batch, export the
reconciled local workspace and verify the imported page and parent in
`tests/ui.rs`. Existing import, hierarchy and temporary-session regressions
cover the normal paths.

## Plan

- [x] Observe the ignored local add errors during import completion.
- [x] Apply acknowledged batches atomically and reconcile from the server.
- [x] Surface unreconciled failures and request a reload.
- [x] Run the focused regression and full suite.

The reconciliation regression first failed because applying an acknowledged
batch ignored the missing parent and never refreshed the local workspace. With
atomic application and authoritative reload, the local export contains the
imported hierarchy. The default Cargo suite passed.
