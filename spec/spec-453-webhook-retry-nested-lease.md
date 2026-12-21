# Spec 453 - Avoid nested workspace lease on webhook retry endpoint

## Purpose and evidence

Resolve R11-04. The clustered HTTP request pipeline already holds the
workspace lease, but `/api/v2/webhook_deliveries/retry` called the
background-guarded `retry_webhook_deliveries`, which attempted to acquire the
same node lease again. The coordinator rejected re-acquisition, the error was
logged and swallowed, and the route returned 200 without retrying pending
deliveries.

## Acceptance criteria

- Request handlers running inside the request workspace lease call the local
  webhook retry operation without acquiring another lease.
- A clustered POST `/api/v2/webhook_deliveries/retry` updates pending
  deliveries' `next_attempt_at` in memory and in the shared durable store and
  returns the updated delivery list.
- Standalone/background callers of `retry_webhook_deliveries` keep the cluster
  guard.

## Test scenarios

- `tests/cluster.rs`: seed a stale pending webhook delivery; POST the retry
  endpoint as owner on clustered node A; assert response and durable collab
  next-attempt timestamp changed from the stale value.

## Plan

- [x] Call the local retry operation from the HTTP route.
- [x] Keep guarded retry for worker/direct cluster callers.
- [x] Add clustered HTTP retry regression.

## Verification

- Red, `cargo test --locked --no-default-features --test cluster clustered_http_webhook_retry_updates_pending_deliveries` returned the stale `next_attempt_at` unchanged after POST retry.
- Green, the same test passes: response and durable shared collab both carry the refreshed retry timestamp.
- The HTTP route now calls `retry_webhook_deliveries_local` inside the existing request lease; standalone callers keep the cluster guard.
