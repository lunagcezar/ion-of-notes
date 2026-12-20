# Spec 424 — Resume interrupted cluster reset recovery

## Purpose and scope

Address R8-03 from the eighth review. Record an outstanding reset and its
resume sequence while the node reloads authoritative state. A reset completes
after the reload, local CRDT and cache invalidation, and realtime notification.

## Acceptance criteria

- Given a gap in retained history, when either shared state load fails, then
  the node keeps its reset pending and sends no success notification.
- Given a pending reset, when both authoritative loads succeed, then the node
  publishes one `Resync` and acknowledges only the reset's saved sequence.
- Given events published during the outage, when the reset completes, then
  later pulls can still process those events from the saved sequence.

## Test scenarios and plan

- [x] Overflow the in-memory event log, fail the workspace reload and then
  the collaboration reload, publish another event, and restore storage.
- [x] Assert one resync after both loads succeed and subsequent event delivery.
- [x] Preserve the reset target until its required effects complete. The
  existing two-node cluster integration suite covers the changed boundary.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster
  interrupted_cluster_reset_notifies_once_and_preserves_later_events`
  returned success while the collaboration state was still unavailable.
- Green, `cargo fmt --check` and `cargo test --locked --all-targets
  --no-default-features --no-fail-fast --quiet` (531 tests).
