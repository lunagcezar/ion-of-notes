# Spec 431 — Classify cluster failures by recovery action

## Purpose and scope

Implement typed failures and recovery policies recommended in section 10.3 of
the eighth review. Preserve failure context when cluster operations cross HTTP
and realtime transport boundaries.

## Acceptance criteria

- Given a shared storage or coordination failure, when a cluster operation
  fails, then its error exposes its phase and underlying cause.
- Given an event cannot complete because authoritative state is unavailable,
  when consumption resumes, then it retries the unacknowledged event.
- Given a malformed CRDT event cannot be applied, when the consumer detects
  it, then it schedules authoritative reset recovery through that sequence.
  Subsequent events wait until recovery completes and a resync is announced.
- Given a durable transaction reports an uncertain outcome, when the caller
  receives the error, then it retains the cause for reconciliation.

## Test scenarios and plan

- [x] Publish malformed CRDT input and a later valid event. Fail the reset
  reload once, recover, and observe resync followed by the later event.
- [x] Update existing outage tests to assert structured failures and causes.
- [x] Preserve HTTP and WebSocket behavior through the existing cluster smoke.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster
  invalid_cluster_event_schedules_authoritative_reset_before_the_suffix`
  repeatedly returned the malformed-event error after storage recovered.
- Green, `cargo test --locked --no-default-features --test cluster --test crdt
  --test realtime` (47 tests) and `cargo test --locked --all-targets
  --no-default-features --no-fail-fast --quiet` (543 tests).
- Green, `cargo fmt --check` and
  `cargo clippy --lib --no-default-features -- -D warnings`.
