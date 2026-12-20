# Spec 447 - Coordinate background collaboration writers across nodes

## Purpose and evidence

Resolve R10-04. Weekly digest, browser-push cleanup and webhook outbox
writers committed full collaboration snapshots from possibly stale local state
without acquiring the shared workspace lease or synchronizing authoritative
state. Digest and browser-push workers also lacked fenced worker ownership, so
two nodes could claim/deliver the same digest or cleanup and overwrite recent
membership/share changes.

## Acceptance criteria

- Every background collaboration mutation acquires the workspace revision
  lease, synchronizes authoritative workspace/collaboration state and event
  catch-up, mutates that fresh state, and commits through the cluster document
  transaction/publication path when clustered.
- Weekly digest claims/completions are fenced with expiring worker leases and
  only one clustered worker receives a due digest delivery. Browser-push
  cleanup also claims worker ownership around the mutation.
- Background digest/webhook/flush mutations preserve concurrent member removal
  and share changes instead of resurrecting stale snapshots.
- Removing a member commits the collaboration change before deleting auth
  records so a failed collaboration transaction does not revoke the session
  while the member remains in the roster.

## Test scenarios

- `tests/cluster.rs`: stale node B claims a due digest after node A removed a
  member and changed a share; B preserves latest state and node A receives no
  second delivery; completing releases worker ownership.
- `tests/cluster.rs`: failed membership removal transaction leaves auth
  sessions intact.
- Existing digest, webhook and cluster suites remain green.

## Plan

- [x] Add a shared cluster-guarded background mutation operation.
- [x] Wrap digest, browser-push cleanup and webhook outbox mutations in the
  guard and add digest/browser worker leases.
- [x] Reorder membership removal auth cleanup and add two-node regressions.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster clustered_digest_worker_claim_preserves_concurrent_roster_and_share_changes` observed node A receiving a second delivery from stale node B state.
- Green, `cargo test --locked --no-default-features --test cluster --test auth --test webhooks` (66 passed).
- Background digest, browser-push cleanup and webhook outbox mutations now run through `with_cluster_guard` (workspace lease + authoritative reload + event catch-up + cluster transaction/publication); digest and push cleanup claim worker leases, digest delivery renews/releases them, and membership removal commits the collaboration change before auth deletion.
