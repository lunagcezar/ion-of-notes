# Spec 423 — Acknowledge applied cluster events

## Purpose and scope

Address R8-02. Treat the node's event cursor as the last successfully applied
or deliberately ignored envelope. Reset handling belongs to spec 424.

## Acceptance criteria

- Given a successful event followed by a required effect that fails, when
  the node polls again, then it retries the failed event and preserves its
  successful prefix.
- Given an event after the failed event, when the dependency recovers, then
  the subsequent event applies only after the failed effect succeeds.

## Test scenarios and plan

- [x] Publish awareness, an access change requiring a workspace reload, and
  a later awareness event. Fail the reload twice and recover. Observe the
  successful prefix once and the suffix only after recovery.
- [x] Move cursor acknowledgment after event application and verify against
  the cluster integration suite. The public event-bus and realtime fixtures
  cover this change without a new process or listener smoke test.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster
  failed_cluster_event_is_retried_without_replaying_the_applied_prefix`
  returned success on the second pull while the shared workspace was missing.
- Green, `cargo fmt --check` and
  `cargo test --locked --no-default-features --test cluster` (18 tests).
- Green, `cargo test --locked --all-targets --no-fail-fast --quiet`
  (761 tests).
