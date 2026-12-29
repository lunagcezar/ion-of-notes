# Spec 402 — Authoritative workspace revision coordination

## Purpose and evidence

ADR-023 requires an authoritative workspace revision and a single-writer lease
per workspace for multi-node operation. A node must not dispatch against a
stale local projection or commit an older revision after another node has
written.

## Acceptance criteria

- `RevisionCoordinator` provides `acquire` (exclusive timed lease per
  workspace/node), `revision` and `commit` (lease-owner only, monotonic; stale
  commit is rejected).
- A `WorkspaceServer` with `ClusterWiring` acquires the lease around every
  request, reloads the shared workspace/collaboration store before dispatch,
  commits the new workspace revision only on successful mutation and releases
  the lease on every path.
- Concurrent requests from two nodes serialize; the final shared store contains
  both node edits and the recorded revision equals the final workspace version.
- A restarted/new node using the same shared store and cluster wiring recovers
  the latest workspace and upload metadata.

## Test scenarios (written before implementation)

- `tests/cluster.rs` — `revision_coordinator_serializes_write_leases_and_rejects_stale_commits`,
  `two_nodes_share_revisions_uploads_access_and_restart_recovery`,
  `concurrent_writes_on_two_nodes_serialize_under_the_workspace_lease`.

## Design

`src/cluster/revision.rs` implements `RevisionCoordinator` and a deterministic
in-memory lease/condvar adapter with explicit timeout, owner and monotonic
revision checks. `WorkspaceServer` stores optional `ClusterWiring`; clustered
`RequestTransport::handle` wraps dispatch with lease/acquire, sync, commit and
release while non-clustered servers keep the existing path.

## Plan / tasks

- [x] Implement coordinator and integrate server dispatch/state reload.
- [x] Add lease/stale/concurrency/restart regressions.
- [x] Commit and record verification.

## Verification

- Green, `cargo test --locked --no-default-features --test cluster` — all
  revision, concurrent-write and restart-recovery tests pass.
- Limitation: the deterministic lease adapter is in memory; production
  PostgreSQL advisory-lock/revision-row adapter wiring remains an opt-in
  external deployment gate described in the multi-node operations guide.
