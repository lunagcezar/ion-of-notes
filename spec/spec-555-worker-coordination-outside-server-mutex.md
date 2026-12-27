# Spec 555 - Move worker lease coordination outside the shared server mutex

## Purpose and scope

Close the first residual from spec 551. The webhook, digest and browser-push
workers claimed, renewed and released worker leases while holding the shared
`Mutex<WorkspaceServer>`, so a slow or contended PostgreSQL coordination call
blocked unrelated HTTP requests for the whole operation timeout. Clone the
lock-free `ClusterWiring` adapter handles from a short lock section and perform
worker lease claim/renew/release outside the mutex.

## Acceptance criteria

- `WorkspaceServer::cluster_wiring()` returns a cloned `ClusterWiring` and
  `ClusterWiring` exposes `claim_worker`, `renew_worker` and `release_worker`
  using its node id, delegating to the worker coordinator.
- The webhook worker extracts `(ClusterWiring, workspace_id)` under the lock,
  claims outside the lock, rechecks cluster events for preparation, then
  renews outside the lock before applying results. It applies results under
  the lock and releases the worker lease after dropping the lock. A stale
  lease during preparation is released outside the lock.
- The email digest worker lists deterministic lease candidates from a short
  snapshot, claims a candidate outside the lock, calls
  `claim_digest_with_lease` under the guarded claim path (which validates the
  exact job/owner identity against the authoritative reloaded schedule),
  releases unused/stale preclaims outside the lock, renews outside the lock
  after sending, completes local schedule state under the lock, and releases
  the worker lease outside the lock. Existing public digest methods retain
  their behavior.
- The browser-push worker claims its per-subscription lease outside the lock,
  performs guarded removal without claiming/releasing under the lock, and
  releases the worker lease after dropping the lock.
- Regression `tests/cluster.rs::worker_lease_coordination_does_not_hold_server_mutex`
  blocks a worker claim in a gated coordinator and proves another caller can
  acquire the shared server mutex while the claim is blocked.
- The existing clustered digest regression claims its lease through the
  outside-lock wiring and `claim_digest_with_lease`, still preserving newer
  membership/share state and releasing on completion.
- The `worker_lock` PostgreSQL benchmark is updated to run coordination through
  cloned wiring outside the lock; the post-change run records a 0.00 ms waiter
  block during a 76.10 ms contended renewal and is documented in performance
  roadmap section 4.11.

## Design

`src/cluster/mod.rs` adds the wiring-level worker helpers;
`src/server/cluster.rs` exposes `cluster_wiring`; `src/server/web/mod.rs`,
`src/server/email_notifications.rs`, `src/server/weekly_digest.rs` and
`src/server/browser_push.rs` move worker lease operations outside the shared
mutex. Workspace mutations continue through the existing workspace lease and
cluster guard paths.

## Verification

`cargo test --no-default-features --test cluster
worker_lease_coordination_does_not_hold_server_mutex` and
`clustered_digest_worker_claim_preserves_concurrent_roster_and_share_changes`
pass; the `worker_lock` PostgreSQL benchmark reports the improved waiter
latency; fmt, clippy, docs and full gates pass.

## Residual limitations

Workspace state mutations triggered by workers still execute under the shared
server mutex through the existing cluster guard; this spec removes worker
lease coordination latency from that critical section.
