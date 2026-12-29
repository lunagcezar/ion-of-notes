# Spec 422 — Ordered cluster publication retry

## Purpose and scope

Address R8-01 from the eighth review of `b12b2df`. Continue to use the
in-memory pending queue. Restart recovery belongs to spec 428.

## Acceptance criteria

- Given a pending queue, when a publication attempt fails, then the failed
  event and its full unprocessed suffix remain pending in arrival order.
- Given pending work, when a new event arrives, then it joins the queue and
  cannot overtake earlier events. An acknowledged prefix is never replayed.

## Test scenarios and plan

- [x] Repeated failure on the first event preserves all queued identities.
- [x] Partial success retains the remaining identities in order when new
  work arrives during recovery and the bus fails again.
- [x] Implement FIFO acknowledgment and verify with the public cluster
  fixture and default test gate. No additional smoke test is needed because
  this change operates on the existing event-bus port.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster cluster_publish`
  reproduced the loss of two events on the first failure and one event after a
  successful prefix.
- Green, `cargo test --locked --no-default-features --test cluster` (17 tests)
  and `cargo test --locked --all-targets --no-default-features --no-fail-fast
  --quiet` (529 tests).
- Green, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  and `cargo clippy --all-targets --no-default-features -- -D warnings`.
